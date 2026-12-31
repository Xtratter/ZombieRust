use crate::level::Solid;
use glam::{Quat, Vec3};

// std430. Для внутренней вершины lo.w указывает на первый узел за поддеревом.
// Для листа hi.w задаёт форму. Статическое дерево и герой идут последовательно.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Node {
    lo: [f32; 4],
    hi: [f32; 4],
    a: [f32; 4],
    b: [f32; 4],
    c: [f32; 4],
}

impl Node {
    pub fn projection(&mut self, matrix: [f32; 16]) {
        self.hi.copy_from_slice(&matrix[..4]);
        self.a.copy_from_slice(&matrix[4..8]);
        self.b.copy_from_slice(&matrix[8..12]);
        self.c.copy_from_slice(&matrix[12..]);
    }
    pub fn focus(&self) -> [f32; 2] {
        [self.lo[0], self.lo[2]]
    }
    pub fn cuboid(s: Solid, rot: Quat, offset: Vec3) -> Self {
        let center = rot * ((s.min + s.max) * 0.5) + offset;
        let half = (s.max - s.min) * 0.5;
        let x = rot * Vec3::X;
        let extent = x.abs() * half.x + Vec3::Y * half.y + (rot * Vec3::Z).abs() * half.z;
        Self {
            lo: (center - extent).extend(0.).to_array(),
            hi: (center + extent).extend(1.).to_array(),
            a: center.extend(0.).to_array(),
            b: half.extend(0.).to_array(),
            c: x.extend(0.).to_array(),
        }
    }

    pub fn triangle(a: Vec3, b: Vec3, c: Vec3) -> Self {
        Self {
            lo: (a.min(b).min(c) - Vec3::splat(0.0001))
                .extend(0.)
                .to_array(),
            hi: (a.max(b).max(c) + Vec3::splat(0.0001))
                .extend(2.)
                .to_array(),
            a: a.extend(0.).to_array(),
            b: (b - a).extend(0.).to_array(),
            c: (c - a).extend(0.).to_array(),
        }
    }

    fn bounds(nodes: &[Self]) -> Self {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for n in nodes {
            lo = lo.min(Vec3::from_slice(&n.lo));
            hi = hi.max(Vec3::from_slice(&n.hi));
        }
        Self {
            lo: lo.extend(0.).to_array(),
            hi: hi.extend(0.).to_array(),
            ..Default::default()
        }
    }

    fn tree(nodes: &mut [Self], out: &mut Vec<Self>) {
        if nodes.len() == 1 {
            out.push(nodes[0]);
            return;
        }
        let root = out.len();
        let bounds = Self::bounds(nodes);
        out.push(bounds);
        let span = Vec3::from_slice(&bounds.hi) - Vec3::from_slice(&bounds.lo);
        let axis = if span.x >= span.y && span.x >= span.z {
            0
        } else if span.y > span.z {
            1
        } else {
            2
        };
        nodes.sort_unstable_by(|a, b| {
            (a.lo[axis] + a.hi[axis]).total_cmp(&(b.lo[axis] + b.hi[axis]))
        });
        let (left, right) = nodes.split_at_mut(nodes.len() / 2);
        Self::tree(left, out);
        Self::tree(right, out);
        out[root].lo[3] = out.len() as f32;
    }
}

#[derive(Default)]
pub struct Tree {
    pub leaves: Vec<Node>,
    pub nodes: Vec<Node>,
    fixed: usize,
}

impl Tree {
    pub fn seal(&mut self) {
        if self.leaves.is_empty() {
            return;
        }
        self.nodes.reserve(self.leaves.len() * 2 + 16);
        self.nodes.push(Node::default());
        Node::tree(&mut self.leaves, &mut self.nodes);
        self.fixed = self.nodes.len();
        self.leaves.clear();
    }

    pub fn update(&mut self, feet: Vec3) {
        if self.fixed == 0 {
            return;
        }
        self.nodes.truncate(self.fixed);
        if !self.leaves.is_empty() {
            let mut hero = Node::bounds(&self.leaves);
            hero.lo[3] = (self.fixed + 1 + self.leaves.len()) as f32;
            self.nodes.push(hero);
            self.nodes.extend_from_slice(&self.leaves);
        }
        self.nodes[0].lo = feet.extend(self.nodes.len() as f32).to_array();
        self.leaves.clear();
    }
}

#[test]
fn hierarchy_covers_rotated_box_and_triangle() {
    let mut tree = Tree::default();
    let solid = Solid {
        min: Vec3::splat(-1.),
        max: Vec3::splat(1.),
        rise: 0.,
        color: Vec3::ZERO,
    };
    let rot = Quat::from_rotation_y(0.7);
    let center = Vec3::new(1., 2., 3.);
    let b = Node::cuboid(solid, rot, center);
    let c = rot * Vec3::ONE + center;
    assert!(c.cmpge(Vec3::from_slice(&b.lo)).all() && c.cmple(Vec3::from_slice(&b.hi)).all());
    tree.leaves.push(b);
    tree.leaves
        .push(Node::triangle(Vec3::ZERO, Vec3::X, Vec3::Z));
    tree.seal();
    tree.leaves.push(b);
    tree.update(center);
    assert_eq!(tree.nodes[0].lo[3], 6.);
    assert_eq!(tree.nodes[1].lo[3], 4.);
    assert_eq!(tree.nodes[4].lo[3], 6.);
    assert_eq!(tree.nodes[5].hi[3], 1.);
    assert_eq!(std::mem::size_of::<Node>(), 80);
    assert_eq!(center, Vec3::from_slice(&tree.nodes[0].lo));
    tree.update(center);
    assert_eq!(tree.nodes.len(), 4);
}

// Вторичное дерево строится из видимых граней, сохраняя исходные
// индексы материалов и средний цвет. Прямые тени используют своё дерево.
#[cfg(test)]
impl Tree {
    pub fn secondary(vertices: &[crate::scene::Vertex]) -> Self {
        let mut tree = Self::default();
        tree.add_surfaces(vertices);
        tree.seal();
        tree.update(Vec3::ZERO);
        tree
    }

    pub fn add_surfaces(&mut self, vertices: &[crate::scene::Vertex]) {
        for face in vertices.chunks_exact(3) {
            let v = face[0];
            let material = v.material & 255;
            if v.normal == [0.; 3] || matches!(material, 0 | 6 | 8 | 10 | 11) {
                continue;
            }
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(face[i].position));
            let mut node = Node::triangle(a, b, c);
            node.lo[3] = material as f32;
            let linear = v.color.map(|x| {
                if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            });
            [node.a[3], node.b[3], node.c[3]] = linear;
            self.leaves.push(node);
        }
    }
}
