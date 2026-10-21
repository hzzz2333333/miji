# 蜜记 MiJi · 桌面记账

一个轻量的 Windows 桌面记账应用：**Tauri 2 + 系统 WebView2 + 本地 SQLite**，单个 exe，数据全部保存在本机。

界面风格参考了开源项目 [BeeCount（蜜蜂记账）](https://github.com/TNT-Likely/BeeCount)，但代码是独立实现的 Web 前端 + Rust 后端，没有复用其源码。

## 功能

- **记一笔**：支出 / 收入，金额、分类、账户、日期、备注
- **多项目**：日常 / 装修 / 旅行 / 某客户…每笔可归属项目，项目之间独立统计；侧栏可切「全部项目」汇总查看（流水行会标注所属项目）
- **流水**：按月查看，按类型 / 分类 / 账户筛选，关键词搜索
- **概览**：本月支出 / 收入 / 结余、支出构成环形图、近 6 个月趋势、最近流水
- **统计**：近 12 个月趋势、支出与收入分类排行
- **账户**：多账户与余额（现金 / 电子钱包 / 银行卡 / 信用卡），可增删改
- **分类**：支出 10 类 + 收入 6 类内置，可自定义图标与颜色
- **数据**：CSV 导入 / 导出，一键打开数据目录
- **外观**：浅色 / 深色 / 跟随系统
- **快捷键**：`Ctrl + N` 记一笔，`Esc` 关闭弹窗

## 技术结构

```
miji/
├─ ui/                     # 纯静态前端（零构建、零 npm 依赖）
│  ├─ index.html
│  ├─ styles.css           # 设计变量 + 深浅色主题
│  └─ app.js               # 视图渲染、图表（手写 SVG）、调用 Tauri 命令
└─ src-tauri/              # Rust 后端
   ├─ src/main.rs          # 应用入口、状态注入、命令注册
   ├─ src/db.rs            # 建表 + 种子数据（账本/账户/分类）
   ├─ src/models.rs        # 序列化模型
   ├─ src/commands.rs      # 记账 CRUD、统计聚合、CSV 导入导出
   ├─ tauri.conf.json      # 窗口 / 内嵌资源 / 打包配置
   └─ icons/
```

内存数据库选型：`rusqlite`（bundled SQLite），表结构已预留 `updated_at` / `deleted_at`，后续要接同步（WebDAV / BeeCount Cloud API）不用改表。

## 构建

前置：Windows 10/11、WebView2 Runtime（Win11 自带）、VS 2022 Build Tools（C++ 工作负载）、Rust stable。

```powershell
cd miji
.\build.ps1
```

或手动：

```powershell
cargo build --release --manifest-path src-tauri\Cargo.toml
```

产物：`dist\MiJi.exe`（约 4.2 MB，双击即用，无需安装、无需 Node/Python 运行时）。

首次启动会在 `%APPDATA%\com.miji.desktop\` 创建 `miji.db`，导出的 CSV 在 `exports\` 子目录。

## 截图

浅色 · 概览：

![概览](docs/screenshots/overview-light.png)

浅色 · 流水：

![流水](docs/screenshots/transactions-light.png)

分项目管理：

![项目](docs/screenshots/projects-modal.png)

深色 · 概览：

![深色](docs/screenshots/overview-dark.png)


## CSV 导入格式

导入到「当前项目」。需要表头，至少包含「日期」和「金额」两列，其余可选：

```csv
日期,类型,分类,金额,账户,备注
2026-10-01,支出,餐饮,32.50,微信支付,午饭
2026-10-05,收入,工资,12000,银行卡,10月工资
```

日期支持 `2026-10-01` / `2026/10/1` / 带时间的前 10 位；金额支持 `¥1,234.56`、`-32.5`（负数按支出处理）。

导出会多一列「项目」（日期,类型,项目,分类,金额,账户,备注），导入时会忽略该列。

## 许可与致谢

- 本项目供个人使用。
- UI 灵感来自 BeeCount，BeeCount 采用 Business Source License；本项目未复制其代码，仅参考交互与视觉风格。
