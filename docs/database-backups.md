# 数据库备份配置

数据库备份默认使用当前项目的 `DATABASE_URL`（也就是后端配置里的数据库）。在“系统管理 → 数据库备份 → 立即备份”中选择“当前项目数据库（默认）”即可。

在「系统设置 → 数据库连接」中新建或编辑 PostgreSQL 连接，填写目标库名，可先测试连接再保存。这里与「数据库管理」共用当前账户的连接记录。「我的默认备份库」决定该账户打开手动备份窗口时预选哪一个库，每次备份都可重新选择。定时任务的目标由任务自己的 `connection_id` 决定。

「系统设置 → 主数据库生命周期」也可新建连接。保存连接后会选中可写目标；切换主库仍需单独执行「验证迁移并应用」并重启服务。

已保存连接的名称只是显示名称。要备份指定库，请填写连接的「默认数据库」字段；留空时 PostgreSQL 会使用连接默认库。还原窗口从归档读取实际库名和可选表数。如果显示 0 张可选表且没有表数据条目，需要从含有业务表的数据库重新创建备份。

备份推送目标可以在创建备份时选择，也可以留空使用系统设置中的默认目标。Telegram 群组在“系统设置”中编辑 `backup.telegram_destinations`，格式如下：

```json
[
  {
    "id": "production",
    "name": "生产群",
    "bot_token": "123456:your-bot-token",
    "chat_id": "-1001234567890",
    "enabled": true
  },
  {
    "id": "staging",
    "name": "测试群",
    "bot_token": "123456:your-bot-token",
    "chat_id": "-1009876543210",
    "enabled": true
  }
]
```

目标填写 `telegram` 会发送到所有启用的 Telegram 目标，填写 `telegram:production` 或 `telegram:staging` 可以只发送到指定群组。成功的 PostgreSQL 备份会作为文件上传，同时附带备份摘要；旧的单个 `backup.telegram_bot_token` 和 `backup.telegram_chat_id` 配置仍然兼容。

国内网络访问 Telegram 时，在“系统设置”中编辑 `http_client.runtime`，保留其他字段并设置代理：

```json
{
  "enabled": true,
  "request_timeout_seconds": 120,
  "connect_timeout_seconds": 20,
  "pool_idle_timeout_seconds": 90,
  "proxy_enabled": true,
  "proxy_url": "http://127.0.0.1:7890",
  "danger_accept_invalid_certs": false,
  "user_agent": null
}
```

`proxy_url` 支持 HTTP、HTTPS 和 SOCKS5，例如 `socks5://127.0.0.1:1080`。这个代理是后端出站 HTTP 的全局代理，因此 Telegram、Webhook 等推送都会使用它。`pg_dump` 需要安装在运行后端的机器上。

定时任务的 payload 可以指定数据库和推送目标，例如：

```json
{
  "connection_id": 12,
  "delivery_targets": ["telegram:production", "telegram:staging"]
}
```

省略 `connection_id` 时定时任务仍备份当前项目数据库；省略 `delivery_targets` 时使用 `backup.delivery_targets` 的默认配置。

## 推送到素材库

在「系统管理 → 数据库备份 → 立即备份 → 推送目标」中选择「素材库 · 存储配置 / 存储桶」。已有备份可在对应行点击「推送」重新选择目标。详情中的 `library:<桶ID>` 会显示推送结果及素材编号。素材库使用原备份文件名，记录大小和 SHA-256，文件可见性默认设为私有。请为数据库备份选择访问权限合适的存储桶。

手动任务、定时任务和系统默认目标都接受相同的目标格式。例如只推送到素材库 42 时使用 `{"delivery_targets":["library:42"]}` 作为定时任务 payload。执行账户需要素材上传权限，并且能访问该桶。再次向同一桶推送同一备份会复用已有素材。

## 从备份还原

1. 在备份记录上点击「还原」。系统读取本地归档并校验大小和 SHA-256，显示源数据库、PostgreSQL 版本及归档内带数据条目的表。还原使用该记录对应的数据库连接。
2. 选择「指定表」，可按 schema 或表名查找并多选。目标库必须已有兼容的表结构。系统用一个事务替换这些表的行，按目标库的外键依赖加载数据，并恢复归档中这些表所拥有的自增序列位置。若有未选表引用选定表，可将关联表一并选入。任何一步失败都会回滚。
3. 选择「全部表（整库还原）」会用归档中的定义和数据重建对象，包括索引和约束。输入 `RESTORE DATABASE` 后确认。两种还原都会先在同一目标库创建安全备份；还原详情可查看结果、错误和安全备份编号。

服务器需要可执行的 `pg_dump`、`pg_restore` 和 `psql`。已保存的外部连接需要启用写入才能还原。还原时读取备份详情中的本地路径；如果文件已丢失，可从素材库下载对应的归档，放回该路径后重新打开还原窗口。

接口 `GET /api/admin/backups/{id}/archive` 返回表清单。调用 `POST /api/admin/backups/{id}/restore` 时，用清单中的数字 ID 提交指定表，例如 `{"confirm_phrase":"RESTORE DATABASE","table_ids":[3101,3102]}`。整库还原只传 `confirm_phrase`，空数组及未知 ID 会被拒绝。
