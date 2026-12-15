# Pigment：程序化低模导出

本分支的独立命令行工具。用 Python 3.10+ 标准库定义形状，Rust 生成带线性顶点色、硬边法线和刚性关节的 GLB。模型以米为单位，+Y 朝上、+Z 朝前。源稿是 Python 或 JSON，工作台不负责回写脚本。

从仓库根目录执行：

```sh
cargo build --locked --manifest-path workbench/console/native-paint/Cargo.toml --example pigment
python tools/pigment/test_pigment.py
```

把 `tools/pigment` 加到 Python 搜索路径，调用示例：

```python
from pigment import Model

m = Model()
m.joint('Frame')
m.plank((0,.5,0), (.16,1,.12), 'a45824', pins='f5c260')
m.hinge((0,.8,.09), (0,0,1), .09, .16, '583428', 'ffb632')
m.joint('Wheel', (0,.8,.14))
m.gear((0,.8,.14), (0,0,1), .24, .06, 12, '49bba2')
m.export('workbench/console/native-paint/target/debug/examples/pigment', 'wheel.glb', budget=900)
```

每次 `joint` 开启独立运动组，坐标均为模型空间。同组零件合并为一个网格。导出成功后替换目标；预算按三角面计。Python 库可用：

- `mesh(vertices, faces, color)`：顶点和零基索引面，外侧看逆时针。使用简单平面多边形，可凹，不支持孔和自交；复杂面请自行拆分。颜色是六位 sRGB 或按面循环的配色列表。
- `box`、`plank`：默认十二条边单段倒角，宽度限制为最短边的 24%，`bevel=0` 关闭。`roll` 为绕 Z 的弧度，木板 `pins` 指定正面铆钉颜色。
- `loft`：按路径方向连接等点数截面。`pipe`：折线路径和单一或逐点半径，适用于分节步足与管件，避免急折自交。`rivet`、`hinge`、`gear` 接受轴向；齿轮为带中心孔的装饰几何。

Rust 入口 `pigment scene.json joints.json out.glb` 要求新目标文件。`joints.json` 形如 `{"Frame":[0,0,0]}`。`scene.json` 可用原始 `arachne-part-scene-v2`（可加前置 `--separate`），或以下三角面格式，按面给色：

```json
{"format":"pigment-geometry-v1","meshes":[{"joint":"Frame","vertices":[[0,0,0],[1,0,0],[0,1,0]],"triangles":[[0,1,2]],"colors":["#ff8050"]}]}
```

Godot 4.7.2 Compatibility 四视图，需图形显示环境。传入绝对路径，输出目录需存在；GLB 和 PNG 后可追加项目着色器路径，以及要隐藏的节点名称（例如 `Cargo`）。

```sh
godot --path /path/to/project --rendering-method gl_compatibility -s /path/to/arachne/tools/pigment/preview.gd -- /path/to/wheel.glb /path/to/wheel.png
```
