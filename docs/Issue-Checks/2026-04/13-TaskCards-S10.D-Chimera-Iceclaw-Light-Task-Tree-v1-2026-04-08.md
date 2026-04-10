# 13-TaskCards-S10.D-Chimera-Iceclaw-Light-Task-Tree-v1-2026-04-08

## T01

新增轻任务树所需 schema：`task relation / assignment / attempt / event`。

## T02

新增 domain types / enums，保证状态显式、序列化稳定。

## T03

实现核心 service 方法：

- create child
- claim
- start attempt
- append event
- complete
- fail
- retry
- suspend
- resume
- cancel

## T04

实现 root / child 聚合状态规则。

## T05

补 tree query / debug 输出。

## T06

补 focused tests：

- root only
- child success
- fail then retry success
- suspend then resume
- cancel path
- duplicate retry safety

## T07

做 `chimera-core -> chimera-iceclaw` focused smoke，确认旧 acceptance 路径未回归。

## T08

回填 checks / rollout note / 验收结论。
