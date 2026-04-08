# 12-TaskPackage-S10.D-Chimera-Iceclaw-Light-Task-Tree-v1-2026-04-08

## 目标

在 `ironelf / chimera-iceclaw` 中落地轻任务树骨架，为已受理任务补足 durable 的执行期结构：

- `task`
- `assignment`
- `attempt`
- `event`
- parent / child relation

重点不是智能规划，而是 durable 的执行管理。

## 范围

### 本轮纳入

1. 子任务关系
2. assignment / ownership
3. attempt / retry index
4. suspend / resume / cancel
5. progress / terminal event
6. root task 聚合状态
7. 与当前 `TaskIntent -> TaskReceipt` 兼容

### 本轮不纳入

1. 自动 planner
2. DAG 调度器
3. 技能治理重构
4. memory 统一
5. UI / 看板产品化

## 最小模型

- `task`
- `assignment`
- `attempt`
- `event`

建议状态：

- task: `queued / running / waiting / suspended / done / failed / cancelled`
- attempt: `started / succeeded / failed / aborted`

## 核心要求

1. 旧路径兼容：没有 child task 时，当前一节点任务流保持可用。
2. 持久化优先：每次关键状态变化都要写 durable event。
3. 可恢复：支持 retry / suspend / resume / cancel。
4. 可解释：final summary 不靠 prompt 猜，而由 durable facts 汇总。
5. 可回退：schema 与服务改动必须 additive。

## 交付物

1. additive migration
2. domain / service 实现
3. focused tests
4. tree query / debug 输出
5. docs backfill 与 checks 记录
