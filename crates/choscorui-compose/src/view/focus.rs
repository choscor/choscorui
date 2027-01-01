use super::View;
use super::host::Cx;
use super::layout::{Alignment, overlay_node};

pub struct FocusFrame<V> {
    content: V,
}

impl<V: View> FocusFrame<V> {
    pub fn new(content: V) -> Self {
        Self { content }
    }
}

impl<V: View> View for FocusFrame<V> {
    fn mount(self, cx: &mut Cx) {
        let node = overlay_node(cx, Alignment::FILL);
        cx.inner.data(node).focus_frame = true;
        let env = cx.env.clone();
        cx.within(node, env).mount(self.content);
    }
}
