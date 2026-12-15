"""Run after cargo build --locked --example pigment."""
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest

from pigment import Model


ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / 'workbench/console/native-paint/target/debug/examples' / (
    'pigment.exe' if os.name == 'nt' else 'pigment')


class GeometryExport(unittest.TestCase):
    def test_concave_panel_and_separate_tip_share_a_moving_joint(self):
        m = Model()
        m.joint('Arm', (3, 0, 0))
        m.mesh([(3,0,0),(5,0,0),(5,1,0),(4,1,0),(4,2,0),(3,2,0)],
               [[0,1,2,3,4,5]], 'ff0000')
        m.mesh([(4,1,0),(5,1,0),(4,2,0)], [[0,1,2]], '00ff00')
        with tempfile.TemporaryDirectory() as folder:
            dest = Path(folder) / 'arm.glb'
            m.export(TOOL, dest)
            data = dest.read_bytes()
        size, = struct.unpack_from('<I', data, 12)
        doc = json.loads(data[20:20+size])
        self.assertEqual(doc['nodes'][0]['translation'], [3,0,0])
        surface, = doc['meshes'][0]['primitives']

        def values(index, fmt):
            acc = doc['accessors'][index]
            view = doc['bufferViews'][acc['bufferView']]
            offset = 28 + size + view.get('byteOffset', 0) + acc.get('byteOffset', 0)
            return list(struct.iter_unpack(fmt, data[offset:offset+view['byteLength']]))

        attrs = surface['attributes']
        pos = values(attrs['POSITION'], '<3f')
        self.assertEqual(min(p[0] for p in pos), 0)
        self.assertEqual(set(values(attrs['NORMAL'], '<3f')), {(0,0,1)})
        colors = values(attrs['COLOR_0'], '<4H')
        indices = [i for i, in values(surface['indices'], '<H')]
        areas = {}
        for i in range(0, len(indices), 3):
            a,b,c = indices[i:i+3]
            self.assertEqual(colors[a],colors[b])
            self.assertEqual(colors[a],colors[c])
            (x,y,_),(u,v,_),(s,t,_) = pos[a],pos[b],pos[c]
            area = ((u-x)*(t-y)-(v-y)*(s-x))/2
            self.assertGreater(area, 0)
            areas[colors[a]] = areas.get(colors[a], 0) + area
        self.assertEqual(areas, {(65535,0,0,65535):3, (0,65535,0,65535):.5})

    def test_bad_faces_do_not_replace_good_output(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            scene, joints, dest = root/'mesh.json', root/'joints.json', root/'out.glb'
            joints.write_text('{"Arm":[0,0,0]}')
            for face, error in [([0,1,3], 'invalid index'), ([0,1,2], 'degenerate')]:
                mesh = dict(joint='Arm', vertices=[[0,0,0],[1,0,0],[2,0,0]],
                            triangles=[face], colors=['#ffffff'])
                scene.write_text(json.dumps(dict(format='pigment-geometry-v1', meshes=[mesh])))
                result = subprocess.run([TOOL, scene, joints, dest], capture_output=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(error.encode(), result.stderr)
                self.assertFalse(dest.exists())
            dest.write_bytes(b'previous')
            m = Model()
            m.joint('Arm')
            m.gear((0,0,0), (0,0,1), 1, .2, 12, 'ffa040')
            with self.assertRaises(ValueError):
                m.export(TOOL, dest, budget=1)
            self.assertEqual(dest.read_bytes(), b'previous')


if __name__ == '__main__':
    unittest.main()
