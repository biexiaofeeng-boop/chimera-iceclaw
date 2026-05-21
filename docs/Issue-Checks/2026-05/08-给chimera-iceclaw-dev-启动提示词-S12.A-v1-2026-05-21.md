# 给 chimera-iceclaw dev agent 的启动提示词：S12.A

请在 `/Users/sourcefire/X-lab/chimera-iceclaw` 开发。

先同步主干并新建分支：`codex/s12-a-tasktree-runtime-truth-v1`。

任务目标：实现 S12.A TaskTree Runtime Truth。基于现有 S10.D 轻任务树和 S11.C skills readiness，不重写架构，把 Iceclaw 的 task tree 升级为执行真相层：记录 root/subtask/assignment/attempt/event/readiness/retry/recovery/final-summary，并保持旧 `TaskIntent -> TaskReceipt` 兼容与故障回退。

必读文档：

- `AGENTS.md`
- `docs/Issue-Checks/2026-04/12-TaskPackage-S10.D-Chimera-Iceclaw-Light-Task-Tree-v1-2026-04-08.md`
- `docs/Issue-Checks/2026-04/13-TaskCards-S10.D-Chimera-Iceclaw-Light-Task-Tree-v1-2026-04-08.md`
- `docs/Issue-Checks/2026-05/01-TaskPackage-S11.C-SkillsIngestion-ServiceReadiness-v1-2026-05-15.md`
- `docs/Issue-Checks/2026-05/05-TaskPackage-S12.A-TaskTreeRuntimeTruth-v1-2026-05-21.md`
- `docs/Issue-Checks/2026-05/06-TaskCards-S12.A-TaskTreeRuntimeTruth-v1-2026-05-21.md`
- `docs/Issue-Checks/2026-05/07-Checks-S12.A-TaskTreeRuntimeTruth-v1-2026-05-21.md`

边界：不做自动 planner、不做重型 DAG、不做 UI、不做 Foundry 自动写入、不替换全部执行路径。只做 durable execution truth、readiness gate、retry/recovery、event-sourced final summary、query/debug output 和兼容性回测。

完成后请更新 `docs/Issue-Checks/2026-05/07-Checks-S12.A-TaskTreeRuntimeTruth-v1-2026-05-21.md`，记录代码改动、测试命令、结果、残余风险和是否可合并。
