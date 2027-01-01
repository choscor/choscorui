use crate::{Dirty, NodeId, Point, PointerEvent, Rect, Transform, Tree, TreeError};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub offset: Point,
    pub shift: Point,
    pub scale: Point,
    pub rotation: f64,
    pub anchor: Point,
}

impl Default for Pose {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Pose {
    pub const IDENTITY: Self = Self {
        offset: Point::new(0.0, 0.0),
        shift: Point::new(0.0, 0.0),
        scale: Point::new(1.0, 1.0),
        rotation: 0.0,
        anchor: Point::new(0.5, 0.5),
    };

    pub fn is_identity(&self) -> bool {
        Self {
            anchor: Self::IDENTITY.anchor,
            ..*self
        } == Self::IDENTITY
    }

    pub fn transform(&self, bounds: Rect) -> Transform {
        let (width, height) = (bounds.size.width, bounds.size.height);
        let moved = Transform::translate(
            self.offset.x + self.shift.x * width,
            self.offset.y + self.shift.y * height,
        );
        if self.scale == Self::IDENTITY.scale && self.rotation == 0.0 {
            return moved;
        }
        let x = bounds.origin.x + self.anchor.x * width;
        let y = bounds.origin.y + self.anchor.y * height;
        Transform::translate(-x, -y)
            .then(Transform::scale(self.scale.x, self.scale.y))
            .then(Transform::rotate(self.rotation))
            .then(Transform::translate(x, y))
            .then(moved)
    }
}

impl Tree {
    pub fn pose(&self, id: NodeId) -> Pose {
        self.poses.get(&id).copied().unwrap_or_default()
    }

    pub fn set_pose(&mut self, id: NodeId, pose: Pose) -> Result<(), TreeError> {
        let bounds = self.bounds(id).ok_or(TreeError::MissingNode)?;
        if !pose.transform(bounds).is_finite() {
            return Err(TreeError::InvalidGeometry);
        }
        if self.pose(id) == pose {
            return Ok(());
        }
        if pose == Pose::IDENTITY {
            self.poses.remove(&id);
        } else {
            self.poses.insert(id, pose);
        }
        self.invalidate(id, Dirty::PAINT.with(Dirty::SEMANTICS))
    }

    fn own_transform(&self, id: NodeId) -> Option<Transform> {
        let pose = self.poses.get(&id).filter(|pose| !pose.is_identity())?;
        Some(pose.transform(self.bounds(id)?))
    }

    pub(crate) fn unposed(&self, id: NodeId, point: Point) -> Option<Point> {
        match self.own_transform(id) {
            Some(transform) => Some(transform.invert()?.apply(point)),
            None => Some(point),
        }
    }

    pub fn window_transform(&self, id: NodeId) -> Transform {
        if self.poses.is_empty() {
            return Transform::IDENTITY;
        }
        std::iter::successors(Some(id), |id| self.parent(*id))
            .filter_map(|id| self.own_transform(id))
            .fold(Transform::IDENTITY, Transform::then)
    }

    pub fn window_bounds(&self, id: NodeId) -> Option<Rect> {
        let bounds = self.bounds(id)?;
        let transform = self.window_transform(id);
        Some(if transform == Transform::IDENTITY {
            bounds
        } else {
            transform.apply_rect(bounds)
        })
    }

    pub fn is_hit(&self, id: NodeId, local: Point) -> bool {
        self.hit_test(self.window_transform(id).apply(local)) == Some(id)
    }

    pub fn local_point(&self, id: NodeId, point: Point) -> Point {
        let transform = self.window_transform(id);
        if transform == Transform::IDENTITY {
            return point;
        }
        transform
            .invert()
            .map_or(point, |inverse| inverse.apply(point))
    }
}

impl PointerEvent {
    #[must_use]
    pub fn at(self, position: Point) -> Self {
        match self {
            Self::Down { button, .. } => Self::Down { position, button },
            Self::Up { button, .. } => Self::Up { position, button },
            Self::Move { .. } => Self::Move { position },
            Self::Wheel { delta, unit, .. } => Self::Wheel {
                position,
                delta,
                unit,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Size;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect::new(Point::new(x, y), Size::new(width, height))
    }

    fn near(a: Point, b: Point) {
        assert!((a.x - b.x).hypot(a.y - b.y) < 1e-9, "{a:?} {b:?}");
    }

    #[test]
    fn a_posed_node_is_hit_where_it_is_drawn() {
        let mut tree = Tree::new(rect(0.0, 0.0, 200.0, 200.0));
        let root = tree.root();
        let card = tree.attach(root, rect(0.0, 0.0, 40.0, 40.0)).unwrap();
        let label = tree.attach(card, rect(0.0, 0.0, 10.0, 10.0)).unwrap();
        let moved = Pose {
            offset: Point::new(100.0, 0.0),
            scale: Point::new(2.0, 2.0),
            anchor: Point::new(0.0, 0.0),
            ..Pose::IDENTITY
        };
        tree.set_pose(card, moved).unwrap();
        assert_eq!(tree.hit_test(Point::new(5.0, 5.0)), Some(root));
        assert_eq!(tree.hit_test(Point::new(115.0, 15.0)), Some(label));
        assert_eq!(tree.hit_test(Point::new(175.0, 75.0)), Some(card));
        near(
            tree.local_point(label, Point::new(115.0, 15.0)),
            Point::new(7.5, 7.5),
        );
        assert_eq!(
            tree.window_bounds(label),
            Some(rect(100.0, 0.0, 20.0, 20.0))
        );
        tree.detach(card).unwrap();
        assert!(tree.poses.is_empty());
    }

    #[test]
    fn a_posed_node_is_hit_outside_a_parent_that_does_not_clip() {
        let mut tree = Tree::new(rect(0.0, 0.0, 200.0, 200.0));
        let root = tree.root();
        let row = tree.attach(root, rect(0.0, 0.0, 40.0, 40.0)).unwrap();
        let chip = tree.attach(row, rect(0.0, 0.0, 20.0, 20.0)).unwrap();
        let wide = tree.attach(row, rect(0.0, 0.0, 90.0, 10.0)).unwrap();
        let moved = Pose {
            offset: Point::new(100.0, 100.0),
            ..Pose::IDENTITY
        };
        tree.set_pose(chip, moved).unwrap();
        assert_eq!(tree.hit_test(Point::new(110.0, 110.0)), Some(chip));
        assert_eq!(tree.hit_test(Point::new(30.0, 5.0)), Some(wide));
        assert_eq!(tree.hit_test(Point::new(80.0, 5.0)), Some(root));
        tree.set_clips(row, true).unwrap();
        assert_eq!(tree.hit_test(Point::new(110.0, 110.0)), Some(root));
    }

    #[test]
    fn a_rotation_turns_about_its_anchor() {
        let bounds = rect(10.0, 10.0, 20.0, 20.0);
        let turn = Pose {
            rotation: std::f64::consts::FRAC_PI_2,
            ..Pose::IDENTITY
        };
        let transform = turn.transform(bounds);
        near(
            transform.apply(Point::new(20.0, 20.0)),
            Point::new(20.0, 20.0),
        );
        near(
            transform.apply(Point::new(30.0, 20.0)),
            Point::new(20.0, 30.0),
        );
        let slide = Pose {
            shift: Point::new(-1.0, 0.5),
            ..Pose::IDENTITY
        };
        near(
            slide.transform(bounds).apply(Point::new(10.0, 10.0)),
            Point::new(-10.0, 20.0),
        );
    }

    #[test]
    fn a_view_shrunk_to_nothing_takes_no_input() {
        let mut tree = Tree::new(rect(0.0, 0.0, 100.0, 100.0));
        let root = tree.root();
        let dot = tree.attach(root, rect(0.0, 0.0, 50.0, 50.0)).unwrap();
        let gone = Pose {
            scale: Point::new(0.0, 0.0),
            ..Pose::IDENTITY
        };
        tree.set_pose(dot, gone).unwrap();
        assert_eq!(tree.hit_test(Point::new(25.0, 25.0)), Some(root));
        let broken = Pose {
            rotation: f64::NAN,
            ..Pose::IDENTITY
        };
        assert_eq!(tree.set_pose(dot, broken), Err(TreeError::InvalidGeometry));
    }
}
