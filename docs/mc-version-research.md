# MC 资源包版本机制调研（用于全版本迁移适配）

> 调研时间：2026-10-17。来源：Minecraft Wiki（minecraft.wiki/w/Pack_format 等）、Mojang 官方快照公告。
> 用途：`ResourcePack-Conversion` 支持任意目标版本的机制分代依据。

## 1. 资源包 pack_format 完整对照表（发布版本粒度）

| 版本区间 | pack_format | 备注 |
|---|---:|---|
| 1.6.1 – 1.8.9 | 1 | |
| 1.9 – 1.10.2 | 2 | |
| 1.11 – 1.12.2 | 3 | 全部文件必须小写命名 |
| 1.13 – 1.14.4 | 4 | `textures/blocks`→`textures/block`、`textures/items`→`textures/item`，大量贴图改名 |
| 1.15 – 1.16.1 | 5 | |
| 1.16.2 – 1.16.5 | 6 | |
| 1.17 – 1.17.1 | 7 | |
| 1.18 – 1.18.2 | 8 | |
| 1.19 – 1.19.2 | 9 | |
| 1.19.3 | 12 | pre-flattening fixers 移除；atlases 目录引入 |
| 1.19.4 | 13 | |
| 1.20 – 1.20.1 | 15 | `legacy_unicode` 字体 provider 移除 |
| 1.20.2 | 18 | **GUI 纹理拆分为 `textures/gui/sprites/`**；`supported_formats` 可选字段引入（快照 23w31a 起） |
| 1.20.3 – 1.20.4 | 22 | **`grass` 方块/物品 ID 改名为 `short_grass`**（1.20.3 起）；仅支持 .png 纹理 |
| 1.20.5 – 1.20.6 | 32 | |
| 1.21 – 1.21.1 | 34 | |
| 1.21.2 – 1.21.3 | 42 | |
| 1.21.4 | 46 | **物品模型定义 `assets/<ns>/items/*.json` 取代 model overrides** |
| 1.21.5 | 55 | **core shader / post-effect 的 JSON 程序定义文件移除**（快照 25w07a）；`enchanted_glint_entity.png`→`enchanted_glint_armor.png` |
| 1.21.6 | 63 | core shader uniform 改为 uniform block |
| 1.21.7 – 1.21.8 | 64 | |
| 1.21.9 – 1.21.10 | 69.0 | **OpenGL 3.3（`#version 330`）**；**`min_format`/`max_format` 取代 `pack_format`**（25w31a 起，含 minor 版本段）；**字体 default.json 出现 `reference` provider（minecraft:include/space、include/default、include/unifont）**；`#moj_import` 使用命名空间路径；program json 此前已移除；管线状态（blend 等）硬编码不可覆写 |
| 1.21.11 | 75.0 | 物品纹理拆分到独立 items atlas（无 mipmaps）；item model 纹理必须来自单一 atlas；blockstate 支持 z 轴旋转；模型支持多轴旋转 |
| 26.1 – 26.1.2 | 84.0 | **渲染管线重构：core shader 全面去 `rendertype_` 前缀**——`rendertype_item_entity_translucent_cull.*`→`item.*`；`rendertype_entity_alpha/decal`、`rendertype_translucent_moving_block` 被移除/合并 |
| 26.2 | 88.0 | **text shader 重构**：`rendertype_text*` 全家（10 个文件）→ `text.*`、`text_background.*`，其余 see_through/intensity 变体移除；beds 改用方块模型；`minecraft:beds` atlas 移除 |
| 26.3 | 97.1 | **trim 调色板纹理移动：`textures/trims/color_palettes/` → `textures/palettes/trim/`**；trim 盔甲资产改为按需生成；OIT 管线（oit_*）与 `clouds.*`、`world_border.*` 去前缀 |

同一 pack_format 区间内的版本，资源包完全互通。

## 2. 机制分代（对迁移工具的行为开关）

| 机制 | 引入版本 | 阈值判断 |
|---|---|---|
| `min_format`/`max_format` 写法 | 1.21.9（25w31a，资源包 format 65.0 起） | `≥ 1.21.9` |
| 物品模型定义 items/*.json | 1.21.4（pack 46） | `≥ 1.21.4` |
| core shader program json 移除 | 1.21.5（25w07a，pack 55） | `≥ 1.21.5` 时删除 |
| 新着色器体系（#version 330、命名空间 moj_import、uniform 移入 include、管线状态硬编码、程序改名） | 1.21.9（pack 69.0） | `≥ 1.21.9` |
| 字体 reference provider 前置 | 1.21.9 | `≥ 1.21.9` |
| `grass` → `short_grass` ID 改名 | 1.20.3（pack 22） | `≥ 1.20.3` 正向改名；`< 1.20.3` 反向 |
| GUI sprites 拆分 | 1.20.2（pack 18） | 工具不做切分，保留原样并提示 |
| `supported_formats` 字段 | 1.20.2 引入（可选）；1.21.9 起被 min/max 取代 | 输出一律不保留 |

## 3. OptiFine CIT 键名（旧→现行）

| 遗留写法 | 现行写法 | 说明 |
|---|---|---|
| `matchItems=` | `items=` | 均被 OptiFine 接受 |
| `enchantmentIDs=` | `enchantments=` | 遗留写法为 1.8 时代数字/简写 ID |
| `texture.<state>=` / `model.<state>=` | 同 | 多状态分纹理/分模型 |

CIT 对 1.21.3 及更早版本仍由 OptiFine（或 CIT Resewn）读取——**迁移到 <1.21.4 的目标版本时 CIT 原样保留、不删除**；迁移到 ≥1.21.4 时转换为原生 items 定义并删除 CIT 目录。

## 4. 旧版 model overrides predicate 键（1.9–1.21.3 有效）

`custom_model_data`、`damage`（0..1 归一化）、`damage_mask`、`lefthanded`、`cooldown`、`time`、`angle`（指南针）、`count`（1.20.x 后期加入）、`blocking`（盾牌）。

## 5. 对各目标版本的迁移行为矩阵（本工具实现）

| 迁移动作 | 目标 <1.20.3 | 1.20.3–1.21.3 | 1.21.4 | 1.21.5–1.21.8 | ≥1.21.9 |
|---|---|---|---|---|---|
| pack.mcmeta | `pack_format=N` | `pack_format=N` | `pack_format=46` | `pack_format=N` | `min_format/max_format` |
| 物品模型 | CIT/overrides 原样保留 | 同左 | CIT→items、删 CIT | 同左 | 同左 |
| 字体 | 原样 | 原样 | 原样 | 原样 | 前置 3 个 reference |
| core shader | GLSL 原样；program json 保留 | 同左 | 同左 | GLSL 原样；**删 program json** | 官方对齐/机械升级；改名；无 program json |
| grass 改名 | short_grass→grass（反向，若输入含新名） | grass→short_grass | 同左 | 同左 | 同左 |

注：
- 着色器"官方对齐"目前内置 1.20.1、1.21.10 与 1.21.11 三套官方基准（`VanillaShaders`）；中间版本目标的 GLSL 保持输入原样 + 警告（1.21.5–1.21.8 的 GLSL 与 1.20.x 同代兼容）。
- 目标版本低于输入包的 pack_format 时（降级），不删除任何内容并输出警告。


## 6. 来源

- https://minecraft.wiki/w/Pack_format （pack_format 全表、里程碑、min/max_format）
- https://www.minecraft.net/en-us/article/minecraft-snapshot-25w07a （1.21.5 移除 shader program json）
- https://minecraft.wiki/w/Java_Edition_1.20.3 （grass→short_grass）
- https://minecraft.wiki/w/Shader （shader 机制）
- https://optifine.readthedocs.io/cit.html （CIT 键名）
- https://minecraft.wiki/w/Item_model_definition （items 定义体系）
- 本项目知识库《Minecraft-ResourcePack-Conversion-KB-1.21.10.md》（1.21.10 实测部分）

## 7. 26.x 的着色器基准分代

| 目标版本 | shader 基准 | 程序改名（输入旧名 → 输出新名） | 被移除（覆写→放弃+警告） |
|---|---|---|---|
| 1.21.9 / 1.21.10 | 1.21.10 | rendertype_entity_translucent_cull → rendertype_item_entity_translucent_cull | — |
| 1.21.11 | 1.21.11 | 同上；`LineWidth` 改为顶点属性 | — |
| 26.1 / 26.1.1 / 26.1.2 | 26.1 | rendertype_item_entity_translucent_cull → item | rendertype_entity_alpha、rendertype_entity_decal、rendertype_translucent_moving_block |
| 26.2 | 26.2 | 26.1 的全部 + rendertype_text → text、rendertype_text_background → text_background | + rendertype_text_{background_see_through,intensity,intensity_see_through,see_through} |
| 26.3 | 26.3 | 26.2 的全部 + rendertype_clouds → clouds、rendertype_world_border → world_border | 同 26.2 |

自定义（非官方对齐）shader 在 26.x 目标下一律放弃并回退原版——26.x 的 uniform block / OIT 管线无法从 1.21.9 形态机械推导。

## 8. 不确定/未核实

- 1.21.4–1.21.8 各版本 items 定义 schema 的细微增量（工具输出保持 1.21.4 兼容形态，未逐一验证 1.21.5+ 新增 property 的可用性）。
- 快照粒度的中间 pack_format 数值（工具按发布版本粒度适配）。
- 26.1.1/26.1.2/26.2 的镜像分支缺 game-version.json，pack_format 取自 Wiki 表（26.1–26.1.2=84.0、26.2=88.0）；1.21.11=75.0 与 26.3=97.1 已由镜像 game-version.json 直接确认。
- 1.21.9 字体 reference provider 的具体引入快照（25w31a 附近，未逐快照核实；以 1.21.9 发布版为准）。
