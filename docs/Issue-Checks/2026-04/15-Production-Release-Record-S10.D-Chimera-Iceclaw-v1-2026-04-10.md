# 15-Production-Release-Record-S10.D-Chimera-Iceclaw-v1-2026-04-10

## 目标

记录 `chimera-iceclaw` 在本机单机基线上的正式生产切换结果，确认：

1. S10.D 轻任务树版本已完成构建与发布
2. `chimera-iceclaw` 当前生产基线已稳定运行
3. 当前 release pointer / rollback pointer 清晰可追溯

## 发布基线

- 仓库：
  - `/Users/sourcefire/X-lab/chimera-iceclaw`
- 发布命令执行时间：
  - `2026-04-10 08:08 +08:00`
- 运行中服务：
  - `chimera-iceclaw`
- 运行中二进制快照：
  - `/Users/sourcefire/.ironclaw/releases/ironclaw-20260409-151532-9106e09`
- 当前 release pointer：
  - `~/.ironclaw/releases/current -> /Users/sourcefire/.ironclaw/releases/ironclaw-20260409-151532-9106e09`
- 当前 rollback pointer：
  - `~/.ironclaw/releases/previous -> /Users/sourcefire/.ironclaw/releases/ironclaw-20260409-144030-dbe66da`

## 相关提交

### 代码 / 数据面提交

- `9106e091608127d84e983f7ebb3a229da497bb6c`
- message:
  - `feat: add light task tree ops release flow`

说明：

- 当前生产运行的 release snapshot 是基于该提交构建得到。
- 该提交包含 S10.D 轻任务树骨架与本地 build / smoke / release / rollback / CI 脚本体系。

### 发布脚本热修复提交

- `da49f190b48dd1996643c0c98f310c080ed7f981`
- message:
  - `fix: tighten service pid detection`

说明：

- 该提交不改变运行中的 Rust 二进制逻辑。
- 它修复 `deploy/macos-service.sh` 对 PID 的误判，避免把 `tail -f ~/.ironclaw/logs/ironclaw.current.log` 误识别成服务进程。
- 正式发布完成依赖该热修复脚本，但当前运行中的二进制快照仍是 `9106e09` 版本。

## 执行命令

### 1. 发布前 CI / 预检

```bash
cd /Users/sourcefire/X-lab/chimera-iceclaw
bash deploy/ci-controlplane.sh
bash deploy/build-local.sh --print-snapshot-path
SKIP_BUILD=true bash deploy/pre_release_check.sh
```

### 2. 正式发布

```bash
cd /Users/sourcefire/X-lab/chimera-iceclaw
bash deploy/release-local.sh --skip-build
```

### 3. 发布后复查

```bash
cd /Users/sourcefire/X-lab/chimera-iceclaw
bash deploy/macos-service.sh status
curl -sS -H 'Authorization: Bearer dev-token' http://127.0.0.1:3000/api/gateway/status | jq
curl -sS -H 'Authorization: Bearer dev-token' \
  http://127.0.0.1:3000/api/control/tasks/8846eaff-ddce-4206-8894-45b78fc518f0/tree | jq
```

## 结果摘要

### A. 发布命令执行成功

`bash deploy/release-local.sh --skip-build` 返回：

- `Release complete`
- `current=/Users/sourcefire/.ironclaw/releases/ironclaw-20260409-151532-9106e09`
- `previous=/Users/sourcefire/.ironclaw/releases/ironclaw-20260409-144030-dbe66da`

### B. 服务进程已切到新快照

独立复查结果：

- `status: running`
- `pid: 91948`
- `binary: /Users/sourcefire/.ironclaw/releases/ironclaw-20260409-151532-9106e09`

### C. 发布后 smoke 通过

发布命令内置 smoke 通过，关键结果：

- `receipt_id = 81c9b753-be70-43dc-addc-14592a80fb40`
- `task_id = 8846eaff-ddce-4206-8894-45b78fc518f0`
- canonical / legacy accept 一致
- tree query 返回：
  - `root_task_id = 8846eaff-ddce-4206-8894-45b78fc518f0`
  - `task_count = 1`
  - `event_count = 1`

### D. Gateway / model 面正常

发布后复查：

- `/api/gateway/status` 正常
- `version = 0.22.0`
- `llm_model = qwen3.5-plus-2026-02-15`
- `enabled_channels = ["http", "gateway"]`

## Docker 说明

当前机器上存在 Docker CLI：

- `/usr/local/bin/docker`

但 daemon 未运行：

- `Cannot connect to the Docker daemon at unix:///var/run/docker.sock`

同时未发现标准 macOS Docker Desktop 应用：

- `/Applications` 下未找到 `Docker.app`

判断：

1. 这台机器目前安装了 Docker 命令行客户端
2. 但没有运行中的 Docker daemon
3. 也不像是已安装并启动了标准 Docker Desktop
4. 因此 `runtime/health` 当前为 `degraded`，属于预期结果

影响：

- 本次 control-plane 发布不受影响
- 若后续需要 runtime plane / sandbox / container job 能力，需要补齐并启动 Docker daemon

## 当前结论

可以确认：

1. `chimera-iceclaw` 已完成当前生产基线发布
2. 当前运行中的生产快照为 `9106e09`
3. 回滚指针已保留到旧快照 `dbe66da`
4. control-plane 主链在发布后仍保持可用
5. Docker daemon 目前未就绪，因此 runtime plane 继续以 `degraded` 形态运行
