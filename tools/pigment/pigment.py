"""Procedural rigid assets, metres, Y up. Standard Python only."""
import json
import subprocess
import tempfile
from itertools import product
from math import cos, sin, sqrt, tau
from pathlib import Path


def add(a, b):
    return tuple(x + y for x, y in zip(a, b))


def mul(v, s):
    return tuple(x * s for x in v)


def sub(a, b):
    return add(a, mul(b, -1))


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    x, y, z = a
    u, v, w = b
    return y*w-z*v, z*u-x*w, x*v-y*u


def unit(v):
    length = sqrt(dot(v, v))
    if length < 1e-10:
        raise ValueError('zero length axis or folded path')
    return mul(v, 1/length)


def basis(axis):
    axis = unit(axis)
    u = unit(cross(axis, (0, 0, 1) if abs(axis[2]) < .95 else (0, 1, 0)))
    return u, cross(axis, u)


def circle(center, u, v, radius, count):
    if count < 3 or radius <= 0:
        raise ValueError('circle needs positive radius and at least three sides')
    return [add(center, mul(add(mul(u, cos(i*tau/count)), mul(v, sin(i*tau/count))), radius))
            for i in range(count)]


def triangulate(vertices, face):
    """Ear clipping for simple planar polygons, preserving input winding."""
    ids = list(face)
    if len(ids) < 3 or len(set(ids)) != len(ids) or any(i < 0 or i >= len(vertices) for i in ids):
        raise ValueError('invalid polygon indices')
    if len(ids) == 3:
        yield ids
        return
    normal = (0, 0, 0)
    for a, b in zip(ids, ids[1:] + ids[:1]):
        normal = add(normal, cross(vertices[a], vertices[b]))
    normal = unit(normal)

    def turn(i, j, k):
        return dot(normal, cross(sub(vertices[j], vertices[i]), sub(vertices[k], vertices[i])))

    while len(ids) > 3:
        for i, b in enumerate(ids):
            a, c = ids[i-1], ids[(i+1) % len(ids)]
            if turn(a, b, c) <= 0:
                continue
            if any(min(turn(a,b,p), turn(b,c,p), turn(c,a,p)) >= -1e-14
                   for p in ids if p not in (a,b,c)):
                continue
            yield [a, b, c]
            ids.pop(i)
            break
        else:
            raise ValueError('cannot triangulate polygon; check winding or self-intersections')
    yield ids


class Model:
    def __init__(self):
        self.joints = {}
        self.meshes = []
        self.active = None

    def joint(self, name, pivot=(0, 0, 0)):
        if name in self.joints:
            raise ValueError(f'duplicate joint: {name}')
        self.joints[name] = pivot
        self.active = name

    def mesh(self, vertices, faces, color):
        if self.active is None:
            raise ValueError('select a joint first')
        triangles, colors = [], []
        for i, face in enumerate(faces):
            tint = color if isinstance(color, str) else color[i % len(color)]
            for tri in triangulate(vertices, face):
                triangles.append(tri)
                colors.append('#' + tint.lstrip('#'))
        self.meshes.append(dict(joint=self.active, vertices=vertices, triangles=triangles, colors=colors))

    def loft(self, rings, color, caps=True):
        """Connect equal rings; normals of the rings point along the path."""
        n = len(rings[0])
        if len(rings) < 2 or n < 3 or any(len(r) != n for r in rings):
            raise ValueError('need two or more equal rings')
        vertices = [p for ring in rings for p in ring]
        faces = []
        for k in range(0, len(vertices)-n, n):
            for i in range(n):
                a, b = k+i, k+(i+1) % n
                faces.append([a,b,b+n,a+n])
        if caps:
            faces.extend([range(n-1,-1,-1), range(len(vertices)-n,len(vertices))])
        self.mesh(vertices, faces, color)

    def box(self, center, size, color, bevel=None, roll=0):
        """Single chamfer on all twelve edges; roll in radians about +Z."""
        if min(size) <= 0 or (bevel is not None and bevel < 0):
            raise ValueError('invalid box dimensions')
        b = min(.012 if bevel is None else bevel, min(size)*.24)
        half = mul(size, .5)
        vertices, faces, ids = [], [], {}
        signs = list(product((-1,1), repeat=3))
        for s in signs:
            for axis in range(3 if b else 1):
                ids[s,axis] = len(vertices)
                vertices.append(tuple(s[i]*(half[i] - (b if i != axis else 0)) for i in range(3)))

        def face(indices):
            p, q, r = (vertices[i] for i in indices[:3])
            if dot(cross(sub(q,p),sub(r,p)),p) < 0:
                indices.reverse()
            faces.append(indices)

        for axis in range(3):
            u, v = (axis+1)%3, (axis+2)%3
            for side in (-1,1):
                ring = [s for s in signs if s[axis] == side]
                face([ids[ring[i],axis if b else 0] for i in (0,1,3,2)])
            if b:
                for s in signs:
                    if s[axis] < 0:
                        t = tuple(-x if j == axis else x for j,x in enumerate(s))
                        face([ids[s,u],ids[s,v],ids[t,v],ids[t,u]])
        if b:
            for s in signs:
                face([ids[s,i] for i in range(3)])
        self.mesh([add(center,(x*cos(roll)-y*sin(roll),x*sin(roll)+y*cos(roll),z))
                   for x,y,z in vertices],faces,color)

    def plank(self, center, size, color, bevel=None, roll=0, pins=None):
        """Board with optional inset fasteners on its +Z side."""
        self.box(center, size, color, bevel, roll)
        if pins:
            w, h, d = size
            radius = min(w, h)*.15
            x, y = (w/2-2*radius,0) if w >= h else (0,h/2-2*radius)
            for side in (-1,1):
                at = add(center,(side*(x*cos(roll)-y*sin(roll)),side*(x*sin(roll)+y*cos(roll)),d/2))
                self.rivet(at,(0,0,1),radius,pins,6)

    def pipe(self, points, radius, color, sides=8, caps=True):
        """Swept solid pipe or tapered limb, using transported cross sections."""
        if len(points) < 2:
            raise ValueError('pipe needs two points')
        radii = [radius]*len(points) if isinstance(radius,(float,int)) else radius
        if len(radii) != len(points):
            raise ValueError('expected one radius per point')
        edges = [unit(sub(b,a)) for a,b in zip(points,points[1:])]
        u, _ = basis(edges[0])
        rings = []
        for i, point in enumerate(points):
            normal = unit(add(edges[max(i-1,0)],edges[min(i,len(edges)-1)]))
            u = unit(sub(u,mul(normal,dot(u,normal))))
            rings.append(circle(point,u,cross(normal,u),radii[i],sides))
        self.loft(rings,color,caps)

    def rivet(self, center, axis, radius, color, sides=8):
        d = mul(unit(axis),radius)
        self.pipe([center,add(center,mul(d,.4)),add(center,mul(d,.65))],
                  [radius,radius,radius*.65],color,sides)

    def hinge(self, center, axis, radius, length, body, cap):
        d = mul(unit(axis),length*.5)
        self.pipe([sub(center,d),add(center,d)],radius,body,12)
        for s in (-1,1):
            self.rivet(add(center,mul(d,s)),mul(d,s),radius*.68,cap)

    def gear(self, center, axis, radius, thickness, teeth, color, bore=None):
        bore = radius*.26 if bore is None else bore
        if teeth < 4 or not 0 < bore < radius*.8 or thickness <= 0:
            raise ValueError('invalid gear parameters')
        u,v = basis(axis)
        d = mul(unit(axis), thickness*.5)
        n = teeth*4
        vertices, faces = [], []
        for c in [sub(center,d),add(center,d)]:
            vertices.extend(circle(c,u,v,bore,n))
            for i, p in enumerate(circle(c,u,v,radius,n)):
                vertices.append(add(c,mul(sub(p,c),1 if i%4 in (1,2) else .8)))
        for i in range(n):
            j = (i+1)%n
            faces.extend([[i,j,j+n,i+n], [i+2*n,i+3*n,j+3*n,j+2*n],
                          [i+n,j+n,j+3*n,i+3*n], [j,i,i+2*n,j+2*n]])
        self.mesh(vertices,faces,color)

    def export(self, tool, output, budget=None):
        output = Path(output).resolve()
        output.parent.mkdir(parents=True,exist_ok=True)
        count = sum(len(m['triangles']) for m in self.meshes)
        if budget is not None and count > budget:
            raise ValueError(f'{output.name}: {count} triangles exceeds {budget}')
        with tempfile.TemporaryDirectory(dir=output.parent) as directory:
            scene, joints, glb = (Path(directory)/n for n in ('scene.json','joints.json','model.glb'))
            scene.write_text(json.dumps(dict(format='pigment-geometry-v1', meshes=self.meshes)), encoding='utf8')
            joints.write_text(json.dumps(self.joints), encoding='utf8')
            subprocess.run([tool,scene,joints,glb],check=True)
            glb.replace(output)
        print(f'{output.name}: {len(self.joints)} joints, {count} triangles')
