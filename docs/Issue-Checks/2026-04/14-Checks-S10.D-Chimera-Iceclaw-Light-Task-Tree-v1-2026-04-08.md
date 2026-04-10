# 14-Checks-S10.D-Chimera-Iceclaw-Light-Task-Tree-v1-2026-04-08

## 检查目标

对 `ironelf` 本轮 S10.D 轻任务树骨架做五类确认：

1. additive schema 是否落地
2. domain / service 是否覆盖核心状态流
3. 旧 `TaskIntent -> TaskReceipt` 路径是否保持兼容
4. focused tests / 编译回测是否覆盖关键改动
5. tree query / debug 面是否可用于后续联调

## 1. 任务范围确认

本轮目标不是做重编排器，而是在当前 control-plane acceptance slice 上增加 durable 的执行期结构。

本轮聚焦：

- 为已接收 root task 增加 one-node tree 初始化
- 支持 child task / assignment / attempt / tree event 的持久化
- 支持 retry / suspend / resume / cancel / rollup
- 增加最小 tree query/debug 路由

本轮不做：

- planner
- DAG scheduler
- 新的 runtime 编排器
- control-plane ingress 重写

## 2. 代码改动范围

本轮核心改动集中在以下文件：

- `src/control_plane.rs`
- `src/channels/web/handlers/control_plane.rs`
- `src/channels/web/server.rs`
- `src/db/mod.rs`
- `src/db/postgres.rs`
- `src/db/libsql/control_plane.rs`
- `src/db/libsql_migrations.rs`
- `src/history/store.rs`
- `migrations/V16__control_task_tree.sql`
- `docs/Issue-Checks/2026-04/00-INDEX-2026-04.md`
- `docs/Issue-Checks/2026-04/12-TaskPackage-S10.D-Chimera-Iceclaw-Light-Task-Tree-v1-2026-04-08.md`
- `docs/Issue-Checks/2026-04/13-TaskCards-S10.D-Chimera-Iceclaw-Light-Task-Tree-v1-2026-04-08.md`
- `docs/Issue-Checks/2026-04/14-Checks-S10.D-Chimera-Iceclaw-Light-Task-Tree-v1-2026-04-08.md`

判断：

- 改动仍聚焦在 control-plane / persistence / route 层
- 没有触碰 runtime bridge 主协议
- 旧 acceptance 路径保持原路由与原 `TaskReceipt` 输出

## 3. 实现抽检

### 已完成

- `src/control_plane.rs`
  - 新增 `ControlTaskState / ControlAssignmentStatus / ControlAttemptState`
  - 新增 `ControlTreeTaskRecord / ControlTaskAssignmentRecord / ControlTaskAttemptRecord / ControlTaskTreeEventRecord / ControlTaskTreeSnapshot`
  - 新增 `create_child_task / claim_task / start_attempt / append_event / complete_task / fail_attempt / retry_task / suspend_task / resume_task / cancel_task / get_task_tree`
  - root task acceptance 时同步初始化 one-node tree
  - 新增 root / child 简单 rollup 与 root summary 回写
- `src/db/mod.rs`
  - 扩展 `ControlPlaneStore` trait，补轻任务树存储操作
- `src/db/libsql/control_plane.rs`
  - 新增 libSQL 侧 tree task / assignment / attempt / tree event 持久化实现
- `src/history/store.rs` + `src/db/postgres.rs`
  - 新增 PostgreSQL 侧同口径实现与 trait delegation
- `migrations/V16__control_task_tree.sql`
  - 新增 PostgreSQL additive schema
- `src/db/libsql_migrations.rs`
  - 新增 libSQL incremental migration 16
- `src/channels/web/handlers/control_plane.rs`
  - 新增 `GET /api/control/tasks/{task_id}/tree`
  - 新增 `GET /api/controlplane/tasks/{task_id}/tree` compatibility alias
- `src/channels/web/server.rs`
  - 新增 tree debug 路由注册

### 兼容性判断

- `POST /api/control/tasks/accept` 保持不变
- `POST /api/controlplane/task-intents` 保持不变
- root-only 路径被实现成 one-node tree，不改变 `TaskReceipt` 形态
- tree 状态通过 root summary 回写 `control_tasks`，为旧单根语义保留兼容收口

## 4. 回测记录

### 已执行命令

```bash
cd /Users/sourcefire/X-lab/ironelf
cargo check --no-default-features --features libsql
cargo check --tests --no-default-features --features libsql
cargo check --no-default-features --features postgres
```

### 当前结果

- `libsql` 编译通过
- `libsql` 测试目标编译通过
- `postgres` 编译通过
- 新增 focused tests 已进入编译面
- tree route 与 control-plane handler 已通过编译

### 已补 focused tests

- `control_plane::tests::accept_task_intent_creates_root_tree_node`
- `control_plane::tests::child_fail_retry_and_complete_updates_rollup`
- `control_plane::tests::suspend_resume_and_cancel_keep_structure`
- `channels::web::handlers::control_plane::tests::tree_route_returns_root_snapshot`

### 尚待完成

- 完整 `cargo test --no-default-features --features libsql control_plane -- --nocapture` 的执行面结果仍待补跑
- cross-repo live smoke 仍待在集成线程执行：
  1. `POST /api/control/tasks/accept`
  2. `GET /api/control/tasks/{task_id}/tree`

说明：

- 当前仓测试目标链接较慢，因此本次先记录“编译面已通过”的证据，不把它写成“已完整执行通过”

## 5. 建议的后续联调命令

```bash
curl -sS -X POST \
  -H 'Authorization: Bearer dev-token' \
  -H 'Content-Type: application/json' \
  --data @/tmp/ironelf-controlplane-smoke.json \
  http://127.0.0.1:3000/api/control/tasks/accept | jq
```

拿到 `task_id` 后：

```bash
curl -sS \
  -H 'Authorization: Bearer dev-token' \
  http://127.0.0.1:3000/api/control/tasks/<task_id>/tree | jq
```

## 6. 当前结论

结论：

- S10.D 第一阶段的 additive schema + domain/service + debug 路由已经落地
- 旧 control-plane acceptance 主链保持兼容
- 双后端编译已过
- focused tests 已补齐并通过 `cargo check --tests`
- 下一步应补完整 `cargo test` 执行与 cross-repo smoke，然后再做提交封口
