//! A UIKit accessibility container backed by the window's GPUI tree.
use super::{MetalView, WindowReference};
use accesskit_consumer::{Node, NodeId, Tree, TreeChangeHandler};
use gpui::{
    A11yCallbacks,
    accesskit::{Action, ActionRequest, Role, Toggled, TreeUpdate},
};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::AnyObject,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSObjectProtocol, NSString};
use objc2_ui_kit::{
    UIAccessibilityElement, UIAccessibilityIdentification, UIAccessibilityTraitButton,
    UIAccessibilityTraitHeader, UIAccessibilityTraitLink, UIAccessibilityTraitNotEnabled,
    UIAccessibilityTraitSelected, UIAccessibilityTraitStaticText,
};
use std::collections::HashMap;

pub(super) struct ElementState {
    window: WindowReference,
    node: NodeId,
}
define_class!(
    #[unsafe(super = UIAccessibilityElement)]
    #[thread_kind = MainThreadOnly]
    #[name = "BruhsGPUIAccessibilityElement"]
    #[ivars = ElementState]
    struct AccessibleElement;
    unsafe impl NSObjectProtocol for AccessibleElement {}
    impl AccessibleElement {
        #[unsafe(method(accessibilityActivate))]
        fn activate(&self)->bool {
            let state=self.ivars();
            state.window.with_window(|w|w.accessibility.borrow().activate(state.node)).unwrap_or(false)
        }
    }
);

// The adapter rebuilds reading order on a tree update while preserving the
// identity of each surviving UIKit element so VoiceOver can keep its cursor.
struct Changes;
impl TreeChangeHandler for Changes {
    fn node_added(&mut self, _: &Node) {}
    fn node_updated(&mut self, _: &Node, _: &Node) {}
    fn focus_moved(&mut self, _: Option<&Node>, _: Option<&Node>) {}
    fn node_removed(&mut self, _: &Node) {}
}
#[derive(Default)]
pub(super) struct Adapter {
    pub(super) callbacks: Option<A11yCallbacks>,
    tree: Option<Tree>,
    cache: HashMap<NodeId, Retained<AccessibleElement>>,
    ordered: Option<Retained<NSArray<AnyObject>>>,
}
impl Adapter {
    pub(super) fn elements(&mut self) -> Option<Retained<NSArray<AnyObject>>> {
        if self.tree.is_none() {
            let update = (self.callbacks.as_ref()?.activation)()?;
            self.tree = Some(Tree::new(update, true));
        }
        self.ordered.clone()
    }
    pub(super) fn update(&mut self, update: TreeUpdate, view: &MetalView) {
        let Some(tree) = &mut self.tree else { return };
        tree.update_and_process_changes(update, &mut Changes);
        let mut old = std::mem::take(&mut self.cache);
        let mut order = Vec::new();
        let mut stack = vec![tree.state().root()];
        while let Some(node) = stack.pop() {
            if node.is_hidden() {
                continue;
            }
            let interactive = node.data().supports_action(Action::Click) || node.is_text_input();
            let label = node.label().or_else(|| node.value()).unwrap_or_default();
            if let Some(rect) = node
                .bounding_box()
                .filter(|r| r.width() > 0. && r.height() > 0. && (!label.is_empty() || interactive))
            {
                let element = old.remove(&node.id()).unwrap_or_else(|| {
                    let obj = AccessibleElement::alloc(view.mtm()).set_ivars(ElementState {
                        window: WindowReference(view.ivars().0.clone()),
                        node: node.id(),
                    });
                    // SAFETY: UIKit requires a live container on the main thread.
                    // MetalView owns the accessibility container for this window.
                    let element: Retained<AccessibleElement> =
                        unsafe { msg_send![super(obj), initWithAccessibilityContainer:view] };
                    let identifier = node.data().author_id().map_or_else(
                        || format!("gpui-{:x}", u128::from(node.id())),
                        str::to_owned,
                    );
                    element.setAccessibilityIdentifier(Some(&NSString::from_str(&identifier)));
                    element
                });
                element.setAccessibilityLabel(Some(&NSString::from_str(&label)));
                let toggled = node.toggled();
                let selected = node.is_selected() == Some(true)
                    || (node.role() == Role::RadioButton && toggled == Some(Toggled::True));
                let value = match node.role() {
                    Role::CheckBox => Some(
                        match toggled {
                            Some(Toggled::True) => "Checkbox, checked",
                            Some(Toggled::Mixed) => "Checkbox, partially checked",
                            _ => "Checkbox, unchecked",
                        }
                        .to_owned(),
                    ),
                    Role::RadioButton => Some("Radio button".to_owned()),
                    Role::Tab => Some("Tab".to_owned()),
                    _ => node.value().filter(|v| v != &label),
                };
                element.setAccessibilityValue(value.as_deref().map(NSString::from_str).as_deref());
                // SAFETY: UIKit exports these immutable accessibility trait constants.
                let traits = unsafe {
                    let role = match node.role() {
                        Role::Button | Role::Tab | Role::CheckBox | Role::RadioButton => {
                            UIAccessibilityTraitButton
                        }
                        Role::Heading => UIAccessibilityTraitHeader,
                        Role::Link => UIAccessibilityTraitLink,
                        _ if interactive => 0,
                        _ => UIAccessibilityTraitStaticText,
                    };
                    role | if selected {
                        UIAccessibilityTraitSelected
                    } else {
                        0
                    } | if node.is_disabled() {
                        UIAccessibilityTraitNotEnabled
                    } else {
                        0
                    }
                };
                element.setAccessibilityTraits(traits);
                // GPUI exports AccessKit bounds in device pixels; UIKit expects points.
                let scale = view.contentScaleFactor();
                element.setAccessibilityFrameInContainerSpace(CGRect::new(
                    CGPoint::new(rect.x0 / scale, rect.y0 / scale),
                    CGSize::new(rect.width() / scale, rect.height() / scale),
                ));
                element.setIsAccessibilityElement(true);
                order.push(Retained::into_super(Retained::into_super(element.clone())).into());
                self.cache.insert(node.id(), element);
                if interactive {
                    continue;
                }
            }
            stack.extend(node.children().rev());
        }
        self.ordered = Some(NSArray::from_retained_slice(&order));
    }
    fn activate(&self, id: NodeId) -> bool {
        let Some(tree) = &self.tree else { return false };
        let state = tree.state();
        let Some(node) = state.node_by_id(id) else {
            return false;
        };
        if node.is_disabled() {
            return false;
        }
        let action = if node.data().supports_action(Action::Click) {
            Action::Click
        } else if node.data().supports_action(Action::Focus) {
            Action::Focus
        } else {
            return false;
        };
        let Some((target_node, target_tree)) = state.locate_node(id) else {
            return false;
        };
        if let Some(callbacks) = &self.callbacks {
            (callbacks.action)(ActionRequest {
                action,
                target_tree,
                target_node,
                data: None,
            });
            true
        } else {
            false
        }
    }
}
