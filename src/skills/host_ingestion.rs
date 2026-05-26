//! Host-side ingestion of shared `chimera-skills` armory contracts.
//!
//! This module reads the shared armory as contract metadata and computes an
//! Iceclaw-local readiness view. It intentionally does not mutate the armory,
//! start services, or trust command probes without host policy.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::time::timeout;

use crate::skills::registry::{check_gating, compute_hash};
use crate::skills::{
    ActivationCriteria, GatingRequirements, LoadedSkill, OpenClawMeta, SkillManifest,
    SkillMetadata, SkillSource, SkillTrust, validate_skill_name,
};

pub const DEFAULT_SHARED_ARMORY_DIR: &str = "/Users/sourcefire/1data/Chimera-Projs/chimera-skills";
pub const DEV_SHARED_ARMORY_DIR: &str = "/Users/sourcefire/X-lab/chimera-skills";

#[derive(Debug, Clone)]
pub struct SharedSkillsHost {
    armory_dir: PathBuf,
    probe_policy: ServiceProbePolicy,
}

impl SharedSkillsHost {
    pub fn new(armory_dir: impl Into<PathBuf>) -> Self {
        Self {
            armory_dir: armory_dir.into(),
            probe_policy: ServiceProbePolicy::from_env(),
        }
    }

    pub fn with_probe_policy(mut self, probe_policy: ServiceProbePolicy) -> Self {
        self.probe_policy = probe_policy;
        self
    }

    pub fn armory_dir(&self) -> &Path {
        &self.armory_dir
    }

    /// Build a lightweight shared-armory summary without probing services.
    pub fn summarize(&self) -> SharedArmorySummary {
        let index_path = self.armory_dir.join("registry").join("skills.index.json");
        let mut summary = SharedArmorySummary {
            active_armory_path: self.armory_dir.display().to_string(),
            index_path: index_path.display().to_string(),
            ..SharedArmorySummary::default()
        };

        if !index_path.is_file() {
            summary.error = Some(format!("index not found: {}", index_path.display()));
            return summary;
        }

        summary.index_found = true;

        match self.load_contracts() {
            Ok(contracts) => {
                summary.contract_count = contracts.len();
                summary.active_contract_count = contracts
                    .iter()
                    .filter(|contract| contract.status == "active")
                    .count();
                summary.disabled_contract_count = contracts
                    .iter()
                    .filter(|contract| contract.status != "active")
                    .count();
                summary.manifest_resolved_count = contracts
                    .iter()
                    .filter(|contract| contract.manifest_path_resolved)
                    .count();
            }
            Err(err) => summary.error = Some(err.to_string()),
        }

        summary
    }

    /// Build runtime skills from active shared-armory contracts.
    ///
    /// These synthetic skills participate in normal deterministic skill
    /// selection while preserving local/workspace skills precedence.
    pub async fn build_runtime_skills(&self) -> anyhow::Result<Vec<LoadedSkill>> {
        let contracts = self.load_contracts()?;
        let mut runtime_skills = Vec::new();

        for contract in contracts {
            if contract.status != "active" {
                continue;
            }

            if !validate_skill_name(&contract.id) {
                tracing::warn!(
                    "Skipping shared-armory skill with invalid id '{}'",
                    contract.id
                );
                continue;
            }

            let requirements = GatingRequirements {
                bins: contract.requirements.bins.clone(),
                env: contract.requirements.env.clone(),
                config: vec![],
            };
            let gating = check_gating(&requirements).await;
            if !gating.passed {
                tracing::debug!(
                    "Skipping shared-armory skill '{}' due to gating: {}",
                    contract.id,
                    gating.failures.join("; ")
                );
                continue;
            }

            runtime_skills.push(contract.into_loaded_skill(&self.armory_dir));
        }

        Ok(runtime_skills)
    }

    pub async fn inspect_all(&self) -> anyhow::Result<Vec<SkillReadinessRecord>> {
        let contracts = self.load_contracts()?;
        let mut records = Vec::with_capacity(contracts.len());
        for contract in contracts {
            records.push(self.evaluate(contract).await);
        }
        Ok(records)
    }

    pub async fn inspect(&self, skill_id: &str) -> anyhow::Result<Option<SkillReadinessRecord>> {
        let token = skill_id.trim();
        for record in self.inspect_all().await? {
            if record.id == token {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }

    fn load_contracts(&self) -> anyhow::Result<Vec<SkillContract>> {
        let index_path = self.armory_dir.join("registry").join("skills.index.json");
        let raw = std::fs::read_to_string(&index_path)
            .map_err(|e| anyhow::anyhow!("failed to read {}: {e}", index_path.display()))?;
        let index: SkillsIndex = serde_json::from_str(&raw)
            .map_err(|e| anyhow::anyhow!("failed to parse {}: {e}", index_path.display()))?;

        let mut contracts = Vec::new();
        for entry in index.skills {
            let manifest_path = self.resolve_manifest_path(&entry);
            let manifest = manifest_path
                .as_ref()
                .and_then(|path| load_manifest(path).ok());
            contracts.push(SkillContract::from_index_and_manifest(
                entry,
                manifest,
                manifest_path,
            ));
        }
        Ok(contracts)
    }

    fn resolve_manifest_path(&self, entry: &IndexSkill) -> Option<PathBuf> {
        let raw = entry
            .manifest_path
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| entry.path.as_deref())?;
        let candidate = self.armory_dir.join(raw);
        if candidate.is_file() {
            return Some(candidate);
        }
        let skill_yaml = candidate.join("skill.yaml");
        if skill_yaml.is_file() {
            return Some(skill_yaml);
        }
        None
    }

    async fn evaluate(&self, contract: SkillContract) -> SkillReadinessRecord {
        let endpoint_ids: BTreeSet<String> = contract
            .service_endpoints
            .iter()
            .map(|item| item.id.clone())
            .collect();
        let mut service_results = Vec::with_capacity(contract.service_endpoints.len());
        for endpoint in &contract.service_endpoints {
            service_results.push(self.probe_policy.probe(endpoint).await);
        }
        let service_by_id: BTreeMap<String, ServiceReadinessRecord> = service_results
            .iter()
            .cloned()
            .map(|item| (item.id.clone(), item))
            .collect();

        let required_services: BTreeSet<String> =
            contract.requirements.services.iter().cloned().collect();
        let missing_contract: Vec<String> = required_services
            .difference(&endpoint_ids)
            .cloned()
            .collect();

        let (readiness, reason) = if contract.status != "active" {
            (
                Readiness::Disabled,
                format!("manifest status={}", contract.status),
            )
        } else if !missing_contract.is_empty() {
            (
                Readiness::Unchecked,
                format!(
                    "missing service endpoint declarations: {}",
                    missing_contract.join(",")
                ),
            )
        } else if required_services.is_empty() {
            (Readiness::Effective, String::new())
        } else {
            readiness_from_services(&required_services, &service_by_id)
        };

        SkillReadinessRecord {
            active_armory_path: self.armory_dir.display().to_string(),
            id: contract.id,
            display_name: contract.display_name,
            owner: contract.owner,
            category: contract.category,
            risk_level: contract.risk_level,
            status: contract.status,
            readiness,
            reason,
            requirements: contract.requirements,
            service_endpoints: service_results,
            entrypoints: contract.entrypoints,
            capabilities: contract.capabilities,
            evidence_required: contract.evidence_required,
            execution_mode: contract.execution_mode,
            fallback_hint: contract.fallback_hint,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ServiceProbePolicy {
    command_allowlist: Vec<String>,
    max_timeout_ms: u64,
}

impl Default for ServiceProbePolicy {
    fn default() -> Self {
        Self {
            command_allowlist: Vec::new(),
            max_timeout_ms: 5_000,
        }
    }
}

impl ServiceProbePolicy {
    pub fn from_env() -> Self {
        let command_allowlist = std::env::var("CHIMERA_SKILLS_COMMAND_PROBE_ALLOWLIST")
            .unwrap_or_default()
            .split("||")
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let max_timeout_ms = std::env::var("CHIMERA_SKILLS_PROBE_MAX_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(5_000)
            .clamp(100, 120_000);
        Self {
            command_allowlist,
            max_timeout_ms,
        }
    }

    pub fn with_command_allowlist(mut self, allowlist: Vec<String>) -> Self {
        self.command_allowlist = allowlist;
        self
    }

    async fn probe(&self, endpoint: &ServiceEndpoint) -> ServiceReadinessRecord {
        let started = std::time::Instant::now();
        let readiness_reason = match endpoint.probe.kind.as_deref() {
            Some("tcp_connect") => self.probe_tcp(&endpoint.probe).await,
            Some("http_get") => self.probe_http(&endpoint.probe).await,
            Some("command") => self.probe_command(&endpoint.probe).await,
            Some(kind) => (
                Readiness::Unchecked,
                format!("unsupported probe kind `{kind}`"),
            ),
            None => (Readiness::Unchecked, "missing probe kind".to_string()),
        };
        ServiceReadinessRecord {
            id: endpoint.id.clone(),
            required: endpoint.required,
            probe_kind: endpoint
                .probe
                .kind
                .clone()
                .unwrap_or_else(|| "unknown".to_string()),
            readiness: readiness_reason.0,
            reason: readiness_reason.1,
            fallback_mode: endpoint.fallback.mode.clone().unwrap_or_default(),
            fallback_description: endpoint.fallback.description.clone().unwrap_or_default(),
            duration_ms: started.elapsed().as_millis() as u64,
        }
    }

    async fn probe_tcp(&self, probe: &ServiceProbe) -> (Readiness, String) {
        let Some(host) = probe.host.as_deref().filter(|value| !value.is_empty()) else {
            return (Readiness::Unchecked, "tcp probe missing host".to_string());
        };
        let Some(port) = probe.port else {
            return (Readiness::Unchecked, "tcp probe missing port".to_string());
        };
        let timeout_ms = self.timeout_ms(probe.timeout_ms);
        let addr = format!("{host}:{port}");
        match timeout(Duration::from_millis(timeout_ms), TcpStream::connect(&addr)).await {
            Ok(Ok(_)) => (Readiness::Effective, format!("tcp connect ok {addr}")),
            Ok(Err(err)) => (
                Readiness::Unavailable,
                format!("tcp connect failed {addr}: {err}"),
            ),
            Err(_) => (
                Readiness::Unavailable,
                format!("tcp connect timed out {addr}"),
            ),
        }
    }

    async fn probe_http(&self, probe: &ServiceProbe) -> (Readiness, String) {
        let Some(url) = probe.url.as_deref().filter(|value| !value.is_empty()) else {
            return (Readiness::Unchecked, "http probe missing url".to_string());
        };
        let timeout_ms = self.timeout_ms(probe.timeout_ms);
        let expected = probe.expect_status.unwrap_or(200);
        let client = match reqwest::Client::builder()
            .timeout(Duration::from_millis(timeout_ms))
            .build()
        {
            Ok(client) => client,
            Err(err) => {
                return (
                    Readiness::Unchecked,
                    format!("http client unavailable: {err}"),
                );
            }
        };
        match client.get(url).send().await {
            Ok(response) if response.status().as_u16() == expected => (
                Readiness::Effective,
                format!("http get ok status={expected}"),
            ),
            Ok(response) => (
                Readiness::Unavailable,
                format!(
                    "http status={}, expected={expected}",
                    response.status().as_u16()
                ),
            ),
            Err(err) => (Readiness::Unavailable, format!("http get failed: {err}")),
        }
    }

    async fn probe_command(&self, probe: &ServiceProbe) -> (Readiness, String) {
        let Some(command) = probe.command.as_deref().filter(|value| !value.is_empty()) else {
            return (
                Readiness::Unchecked,
                "command probe missing command".to_string(),
            );
        };
        if !self.command_allowed(command) {
            return (
                Readiness::Unchecked,
                "command probe blocked by host policy".to_string(),
            );
        }
        let timeout_ms = self.timeout_ms(probe.timeout_ms);
        let mut child = Command::new("sh");
        child.arg("-c").arg(command);
        match timeout(Duration::from_millis(timeout_ms), child.output()).await {
            Ok(Ok(output)) if output.status.success() => {
                (Readiness::Effective, "command probe ok".to_string())
            }
            Ok(Ok(output)) => (
                Readiness::Unavailable,
                format!("command exit={}", output.status.code().unwrap_or(-1)),
            ),
            Ok(Err(err)) => (
                Readiness::Unavailable,
                format!("command probe failed: {err}"),
            ),
            Err(_) => (
                Readiness::Unavailable,
                "command probe timed out".to_string(),
            ),
        }
    }

    fn command_allowed(&self, command: &str) -> bool {
        self.command_allowlist
            .iter()
            .any(|allowed| command == allowed || command.starts_with(&format!("{allowed} ")))
    }

    fn timeout_ms(&self, raw: Option<u64>) -> u64 {
        raw.unwrap_or(self.max_timeout_ms)
            .clamp(100, self.max_timeout_ms.min(120_000))
    }
}

fn readiness_from_services(
    required_services: &BTreeSet<String>,
    service_by_id: &BTreeMap<String, ServiceReadinessRecord>,
) -> (Readiness, String) {
    let mut unchecked = Vec::new();
    let mut unavailable = Vec::new();
    let mut degraded = Vec::new();

    for service_id in required_services {
        let Some(service) = service_by_id.get(service_id) else {
            unchecked.push(service_id.clone());
            continue;
        };
        match service.readiness {
            Readiness::Effective => {}
            Readiness::Unchecked => unchecked.push(service_id.clone()),
            Readiness::Unavailable => {
                if service.fallback_mode.is_empty() || service.fallback_mode == "blocked" {
                    unavailable.push(service_id.clone());
                } else {
                    degraded.push(service_id.clone());
                }
            }
            Readiness::Degraded => degraded.push(service_id.clone()),
            Readiness::Disabled | Readiness::Denied => unavailable.push(service_id.clone()),
        }
    }

    if !unchecked.is_empty() {
        return (
            Readiness::Unchecked,
            format!("service probes unchecked: {}", unchecked.join(",")),
        );
    }
    if !unavailable.is_empty() {
        return (
            Readiness::Unavailable,
            format!("required service probes failed: {}", unavailable.join(",")),
        );
    }
    if !degraded.is_empty() {
        return (
            Readiness::Degraded,
            format!("required service probes degraded: {}", degraded.join(",")),
        );
    }
    (Readiness::Effective, String::new())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Readiness {
    Effective,
    Degraded,
    Unavailable,
    Disabled,
    Denied,
    Unchecked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillReadinessRecord {
    pub active_armory_path: String,
    pub id: String,
    pub display_name: String,
    pub owner: String,
    pub category: String,
    pub risk_level: String,
    pub status: String,
    pub readiness: Readiness,
    pub reason: String,
    pub requirements: SkillRequirements,
    pub service_endpoints: Vec<ServiceReadinessRecord>,
    pub entrypoints: Vec<String>,
    pub capabilities: Vec<String>,
    pub evidence_required: bool,
    pub execution_mode: String,
    pub fallback_hint: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SharedArmorySummary {
    pub active_armory_path: String,
    pub index_path: String,
    pub index_found: bool,
    pub contract_count: usize,
    pub active_contract_count: usize,
    pub disabled_contract_count: usize,
    pub manifest_resolved_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceReadinessRecord {
    pub id: String,
    pub required: bool,
    pub probe_kind: String,
    pub readiness: Readiness,
    pub reason: String,
    pub fallback_mode: String,
    pub fallback_description: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillRequirements {
    #[serde(default)]
    pub env: Vec<String>,
    #[serde(default)]
    pub bins: Vec<String>,
    #[serde(default)]
    pub services: Vec<String>,
}

#[derive(Debug, Clone)]
struct SkillContract {
    id: String,
    display_name: String,
    owner: String,
    category: String,
    risk_level: String,
    status: String,
    requirements: SkillRequirements,
    service_endpoints: Vec<ServiceEndpoint>,
    entrypoints: Vec<String>,
    capabilities: Vec<String>,
    evidence_required: bool,
    execution_mode: String,
    fallback_hint: String,
    manifest_path_resolved: bool,
    tags: Vec<String>,
    notes: Vec<String>,
}

impl SkillContract {
    fn from_index_and_manifest(
        entry: IndexSkill,
        manifest: Option<ManifestSkill>,
        manifest_path: Option<PathBuf>,
    ) -> Self {
        let manifest = manifest.unwrap_or_default();
        let manifest_service_endpoints = manifest
            .interfaces
            .as_ref()
            .map(|interfaces| interfaces.service_endpoints.clone())
            .unwrap_or_default();
        let service_endpoints = if entry.service_endpoints.is_empty() {
            manifest_service_endpoints
        } else {
            entry.service_endpoints
        };
        let requirements = entry.requirements.or(manifest.requires).unwrap_or_default();
        let id = first_non_empty([
            entry.id,
            manifest.id,
            manifest_path_to_id(manifest_path.as_deref()),
        ]);
        let manifest_display_name = manifest
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.display_name.clone());
        let manifest_category = manifest
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.category.clone());
        let manifest_tags = manifest
            .metadata
            .as_ref()
            .map(|metadata| metadata.tags.clone())
            .unwrap_or_default();
        let manifest_risk_level = manifest.risk.as_ref().and_then(|risk| risk.level.clone());
        let manifest_evidence_required = manifest
            .contracts
            .as_ref()
            .and_then(|contracts| contracts.evidence_required);
        let manifest_execution_mode = manifest
            .contracts
            .as_ref()
            .and_then(|contracts| contracts.execution_mode.clone());
        let manifest_fallback_hint = manifest
            .contracts
            .as_ref()
            .and_then(|contracts| contracts.fallback_hint.clone());
        Self {
            display_name: first_non_empty([
                entry.display_name,
                manifest_display_name,
                Some(id.clone()),
            ]),
            owner: first_non_empty([entry.owner, manifest.owner]),
            category: first_non_empty([entry.category, manifest_category]),
            risk_level: first_non_empty([
                entry.risk_level,
                manifest_risk_level,
                Some("low".to_string()),
            ]),
            status: first_non_empty([entry.status, manifest.status, Some("active".to_string())]),
            requirements,
            service_endpoints,
            entrypoints: non_empty_vec(entry.entrypoints, manifest.entrypoints),
            capabilities: entry.capabilities,
            evidence_required: entry
                .evidence_required
                .or(manifest_evidence_required)
                .unwrap_or(false),
            execution_mode: first_non_empty([entry.execution_mode, manifest_execution_mode]),
            fallback_hint: first_non_empty([entry.fallback_hint, manifest_fallback_hint]),
            manifest_path_resolved: manifest_path.is_some(),
            tags: manifest_tags,
            notes: manifest.notes,
            id,
        }
    }

    fn into_loaded_skill(self, armory_root: &Path) -> LoadedSkill {
        let prompt_content = self.runtime_prompt();
        let content_hash = compute_hash(&prompt_content);
        let activation = self.runtime_activation();
        let compiled_patterns = LoadedSkill::compile_patterns(&activation.patterns);
        let lowercased_keywords = lowercased(&activation.keywords);
        let lowercased_exclude_keywords = lowercased(&activation.exclude_keywords);
        let lowercased_tags = lowercased(&activation.tags);

        let manifest = SkillManifest {
            name: self.id.clone(),
            version: "0.0.0".to_string(),
            description: if self.display_name.is_empty() {
                format!("Shared armory contract skill ({})", self.id)
            } else {
                format!("Shared armory contract skill for {}", self.display_name)
            },
            activation,
            metadata: Some(SkillMetadata {
                openclaw: Some(OpenClawMeta {
                    requires: GatingRequirements {
                        bins: self.requirements.bins.clone(),
                        env: self.requirements.env.clone(),
                        config: vec![],
                    },
                }),
            }),
        };

        LoadedSkill {
            manifest,
            prompt_content,
            trust: SkillTrust::Installed,
            source: SkillSource::Bundled(armory_root.join("packs").join(&self.id)),
            content_hash,
            compiled_patterns,
            lowercased_keywords,
            lowercased_exclude_keywords,
            lowercased_tags,
        }
    }

    fn runtime_prompt(&self) -> String {
        let mut lines = vec![
            format!("Shared skill contract: {}", self.id),
            format!("Display: {}", self.display_name),
            format!("Category: {}", self.category),
            format!("Risk level: {}", self.risk_level),
            format!("Execution mode: {}", self.execution_mode),
            format!("Evidence required: {}", self.evidence_required),
        ];

        if !self.entrypoints.is_empty() {
            lines.push(format!("Entry points: {}", self.entrypoints.join(", ")));
        }
        if !self.capabilities.is_empty() {
            lines.push(format!("Capabilities: {}", self.capabilities.join(", ")));
        }
        if !self.requirements.services.is_empty() {
            lines.push(format!(
                "Required services: {}",
                self.requirements.services.join(", ")
            ));
        }
        if !self.fallback_hint.is_empty() {
            lines.push(format!("Fallback hint: {}", self.fallback_hint));
        }
        if !self.notes.is_empty() {
            lines.push("Operational notes:".to_string());
            for note in &self.notes {
                lines.push(format!("- {}", note));
            }
        }

        lines.join("\n")
    }

    fn runtime_activation(&self) -> ActivationCriteria {
        let mut keywords = vec![
            self.id.clone(),
            self.display_name.clone(),
            self.category.clone(),
        ];
        keywords.extend(split_tokens(&self.id));
        keywords.extend(split_tokens(&self.display_name));
        keywords.extend(split_tokens(&self.category));
        keywords.extend(self.entrypoints.iter().flat_map(|item| split_tokens(item)));
        keywords.extend(self.capabilities.iter().flat_map(|item| split_tokens(item)));
        keywords.extend(self.tags.iter().flat_map(|item| split_tokens(item)));

        let mut tags = self.tags.clone();
        if !self.category.is_empty() {
            tags.push(self.category.clone());
        }

        let mut activation = ActivationCriteria {
            keywords: dedup_strings(keywords),
            exclude_keywords: vec![],
            patterns: vec![],
            tags: dedup_strings(tags),
            max_context_tokens: 1200,
        };
        activation.enforce_limits();
        activation
    }
}

fn load_manifest(path: &Path) -> anyhow::Result<ManifestSkill> {
    let raw = std::fs::read_to_string(path)?;
    let manifest = serde_yml::from_str::<ManifestSkill>(&raw)?;
    Ok(manifest)
}

fn first_non_empty(values: impl IntoIterator<Item = Option<String>>) -> String {
    values
        .into_iter()
        .flatten()
        .map(|value| value.trim().to_string())
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

fn non_empty_vec(primary: Vec<String>, fallback: Vec<String>) -> Vec<String> {
    if primary.is_empty() {
        fallback
    } else {
        primary
    }
}

fn manifest_path_to_id(path: Option<&Path>) -> Option<String> {
    path.and_then(|path| path.parent())
        .and_then(|path| path.file_name())
        .map(|value| value.to_string_lossy().to_string())
}

fn split_tokens(input: &str) -> Vec<String> {
    input
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .map(str::trim)
        .filter(|token| token.len() >= 3)
        .map(ToOwned::to_owned)
        .collect()
}

fn dedup_strings(items: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for item in items {
        let token = item.trim().to_string();
        if token.is_empty() {
            continue;
        }
        let folded = token.to_ascii_lowercase();
        if seen.insert(folded) {
            result.push(token);
        }
    }
    result
}

fn lowercased(items: &[String]) -> Vec<String> {
    items.iter().map(|item| item.to_lowercase()).collect()
}

#[derive(Debug, Deserialize)]
struct SkillsIndex {
    #[serde(default)]
    skills: Vec<IndexSkill>,
}

#[derive(Debug, Deserialize)]
struct IndexSkill {
    id: Option<String>,
    path: Option<String>,
    manifest_path: Option<String>,
    status: Option<String>,
    display_name: Option<String>,
    owner: Option<String>,
    category: Option<String>,
    risk_level: Option<String>,
    #[serde(default)]
    requirements: Option<SkillRequirements>,
    #[serde(default)]
    service_endpoints: Vec<ServiceEndpoint>,
    #[serde(default)]
    entrypoints: Vec<String>,
    #[serde(default)]
    capabilities: Vec<String>,
    evidence_required: Option<bool>,
    execution_mode: Option<String>,
    fallback_hint: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ManifestSkill {
    id: Option<String>,
    owner: Option<String>,
    status: Option<String>,
    #[serde(default)]
    requires: Option<SkillRequirements>,
    #[serde(default)]
    entrypoints: Vec<String>,
    metadata: Option<ManifestMetadata>,
    risk: Option<ManifestRisk>,
    contracts: Option<ManifestContracts>,
    interfaces: Option<ManifestInterfaces>,
    #[serde(default)]
    notes: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ManifestMetadata {
    display_name: Option<String>,
    category: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ManifestRisk {
    level: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ManifestContracts {
    evidence_required: Option<bool>,
    execution_mode: Option<String>,
    fallback_hint: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ManifestInterfaces {
    #[serde(default)]
    service_endpoints: Vec<ServiceEndpoint>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServiceEndpoint {
    pub id: String,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub probe: ServiceProbe,
    #[serde(default)]
    pub fallback: ServiceFallback,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServiceProbe {
    pub kind: Option<String>,
    pub timeout_ms: Option<u64>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub url: Option<String>,
    pub expect_status: Option<u16>,
    pub command: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServiceFallback {
    pub mode: Option<String>,
    pub description: Option<String>,
    pub max_age_minutes: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::SkillTrust;
    use tempfile::TempDir;

    fn write_armory() -> TempDir {
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        std::fs::create_dir_all(root.join("registry")).unwrap();
        std::fs::create_dir_all(root.join("packs/web-intel")).unwrap();
        std::fs::write(
            root.join("registry/skills.index.json"),
            serde_json::json!({
                "schema_version": 1,
                "skills": [{
                    "id": "web-intel",
                    "path": "packs/web-intel",
                    "manifest_path": "packs/web-intel/skill.yaml",
                    "status": "active",
                    "display_name": "Web Intel",
                    "owner": "chimera-insight-center",
                    "category": "web-intel",
                    "risk_level": "low",
                    "requirements": {"env": [], "bins": [], "services": ["wm-adapter-api"]},
                    "service_endpoints": [{
                        "id": "wm-adapter-api",
                        "protocol": "http",
                        "required": true,
                        "probe": {"kind": "command", "command": "python3 -c 'print(123)'", "timeout_ms": 1000},
                        "fallback": {"mode": "stale_cache", "description": "use cache", "max_age_minutes": 60}
                    }],
                    "entrypoints": ["web_intel.health_probe"],
                    "capabilities": ["web_intel.health_probe"],
                    "evidence_required": true,
                    "execution_mode": "read_only",
                    "fallback_hint": "use cached web intel"
                }]
            })
            .to_string(),
        )
        .unwrap();
        std::fs::write(
            root.join("packs/web-intel/skill.yaml"),
            "id: web-intel\nstatus: active\n",
        )
        .unwrap();
        temp
    }

    #[tokio::test]
    async fn command_probe_without_policy_is_unchecked() {
        let temp = write_armory();
        let host = SharedSkillsHost::new(temp.path());
        let row = host.inspect("web-intel").await.unwrap().unwrap();
        assert_eq!(row.active_armory_path, temp.path().display().to_string());
        assert_eq!(row.readiness, Readiness::Unchecked);
        assert_eq!(row.service_endpoints[0].readiness, Readiness::Unchecked);
        assert!(row.service_endpoints[0].reason.contains("host policy"));
    }

    #[tokio::test]
    async fn command_probe_with_policy_can_be_effective() {
        let temp = write_armory();
        let host = SharedSkillsHost::new(temp.path()).with_probe_policy(
            ServiceProbePolicy::default().with_command_allowlist(vec!["python3 -c".to_string()]),
        );
        let row = host.inspect("web-intel").await.unwrap().unwrap();
        assert_eq!(row.readiness, Readiness::Effective);
        assert_eq!(row.service_endpoints[0].readiness, Readiness::Effective);
    }

    #[test]
    fn summarize_reads_index_without_probing_services() {
        let temp = write_armory();
        let host = SharedSkillsHost::new(temp.path());
        let summary = host.summarize();
        assert!(summary.error.is_none());
        assert!(summary.index_found);
        assert_eq!(summary.contract_count, 1);
        assert_eq!(summary.active_contract_count, 1);
        assert_eq!(summary.manifest_resolved_count, 1);
        assert_eq!(
            summary.active_armory_path,
            temp.path().display().to_string()
        );
    }

    #[tokio::test]
    async fn build_runtime_skills_from_active_contracts() {
        let temp = write_armory();
        let host = SharedSkillsHost::new(temp.path());
        let skills = host.build_runtime_skills().await.unwrap();
        assert_eq!(skills.len(), 1);
        let skill = &skills[0];
        assert_eq!(skill.manifest.name, "web-intel");
        assert_eq!(skill.trust, SkillTrust::Installed);
        assert!(
            skill
                .prompt_content
                .contains("Entry points: web_intel.health_probe"),
            "shared runtime prompt should include contract entrypoints"
        );
    }
}
