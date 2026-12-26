//! Interface tests of the components, without a visible window: elements are
//! found by role and accessible name, driven by clicks and keys.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, Styled, TestAppContext, VisualTestContext, Window, div,
};
use nexora_i18n::{Lang, Text, msg};
use nexora_ui::testing::{self, Tree};
use nexora_ui::theme::Theme;

use crate::button::Button;
use crate::choice::{Checkbox, Choice, RadioGroup, Switch};
use crate::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use crate::disclosure::Accordion;
use crate::input::SearchInput;
use crate::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use crate::popover::Popover;
use crate::select::{Select, SelectChanged, SelectOption};

type Builder = Box<dyn Fn(&mut Window, &mut Context<Harness>) -> AnyElement>;

/// A window whose content is rebuilt by `build` on each frame; `log` keeps
/// what the components reported.
struct Harness {
    build: Builder,
    focus: gpui::FocusHandle,
}

impl Render for Harness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            // Like the shell: Tab moves the focus, inside an open dialog if any.
            .capture_key_down(|event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab" {
                    nexora_ui::layers::move_focus(!event.keystroke.modifiers.shift, window, cx);
                    cx.stop_propagation();
                }
            })
            .child((self.build)(window, cx))
    }
}

fn setup(cx: &mut TestAppContext, lang: Lang) {
    cx.update(|cx| {
        cx.set_global(Theme::default());
        nexora_ui::i18n::set_language(lang, cx);
    });
}

fn window(
    cx: &mut TestAppContext,
    build: impl Fn(&mut Window, &mut Context<Harness>) -> AnyElement + 'static,
) -> (Entity<Harness>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Harness {
            build: Box::new(build),
            focus,
        }
    });
    cx.run_until_parked();
    (view, cx)
}

type Log = Rc<RefCell<Vec<String>>>;

fn log() -> Log {
    Rc::new(RefCell::new(Vec::new()))
}

#[gpui::test]
fn a_button_is_found_by_name_and_runs_by_click_and_keyboard(cx: &mut TestAppContext) {
    setup(cx, Lang::Fr);
    let events = log();
    let seen = events.clone();
    let (_, cx) = window(cx, move |_, _| {
        let seen = seen.clone();
        Button::new("close", msg!("ui-dialog-close"))
            .on_click(move |_, _, _| seen.borrow_mut().push("clicked".into()))
            .into_any_element()
    });
    let tree = Tree::capture(cx);
    assert!(
        tree.find(Role::Button, "Fermer").is_some(),
        "translated name: {:?}",
        tree.names(Role::Button)
    );
    testing::keys(cx, "tab");
    // The focused button listens to Enter from the next frame on.
    testing::press(cx, "enter");
    assert_eq!(events.borrow().len(), 1, "Tab reaches the button, Enter runs it");
    assert!(testing::click(cx, Role::Button, "Fermer"));
    assert_eq!(events.borrow().len(), 2, "{:?}", events.borrow());
}

#[gpui::test]
fn the_pseudo_language_reaches_every_component_text(cx: &mut TestAppContext) {
    setup(cx, Lang::Pseudo);
    let (_, cx) = window(cx, |_, _| {
        div()
            .child(Button::new("b", msg!("ui-confirm-cancel")))
            .child(Checkbox::new("c", msg!("ui-errorState-retry"), true))
            .into_any_element()
    });
    let tree = Tree::capture(cx);
    let names = tree.names(Role::Button);
    assert!(names.iter().all(|n| n.starts_with('⟦')), "{names:?}");
    assert!(tree.names(Role::CheckBox).iter().all(|n| n.starts_with('⟦')));
}

#[gpui::test]
fn checkbox_switch_and_radio_group_report_their_new_value(cx: &mut TestAppContext) {
    setup(cx, Lang::En);
    let state = Rc::new(RefCell::new((false, false, SharedString::from("dark"))));
    let s = state.clone();
    let (_, cx) = window(cx, move |_, _| {
        let (checked, on, theme) = s.borrow().clone();
        let (a, b, c) = (s.clone(), s.clone(), s.clone());
        div()
            .child(
                Checkbox::new("cb", Text::data("Favourites"), checked)
                    .on_change(move |v, _, _| a.borrow_mut().0 = v),
            )
            .child(Switch::new("sw", Text::data("Fetch"), on).on_change(move |v, _, _| b.borrow_mut().1 = v))
            .child(
                RadioGroup::new(
                    "rg",
                    Text::data("Theme"),
                    vec![
                        Choice::new("system", Text::data("System")),
                        Choice::new("dark", Text::data("Dark")),
                        Choice::new("light", Text::data("Light")),
                    ],
                    theme,
                )
                .on_change(move |v, _, _| c.borrow_mut().2 = v),
            )
            .into_any_element()
    });
    assert!(testing::click(cx, Role::CheckBox, "Favourites"));
    assert!(testing::click(cx, Role::Switch, "Fetch"));
    assert!(testing::click(cx, Role::RadioButton, "Light"));
    assert_eq!(*state.borrow(), (true, true, SharedString::from("light")));
    let tree = Tree::capture(cx);
    assert!(tree.find(Role::RadioGroup, "Theme").is_some());
    // The arrows move inside the group (wrapping).
    testing::click(cx, Role::RadioButton, "Light");
    testing::keys(cx, "down");
    assert_eq!(state.borrow().2, "system");
}

#[gpui::test]
fn tab_goes_from_a_select_to_the_next(cx: &mut TestAppContext) {
    setup(cx, Lang::En);
    let selects = Rc::new(RefCell::new(Vec::<Entity<Select>>::new()));
    let slot = selects.clone();
    let (_, cx) = window(cx, move |window, cx| {
        let mut list = slot.borrow_mut();
        if list.is_empty() {
            for name in ["first", "second"] {
                let options = vec![SelectOption::new("a", Text::data("A"))];
                list.push(cx.new(|cx| Select::new(name, Text::data(name), options, None, cx)));
            }
            window.focus(&list[0].focus_handle(cx), cx);
        }
        div().children(list.iter().cloned()).into_any_element()
    });
    let second = selects.borrow()[1].clone();
    cx.update(Window::focus_next);
    cx.run_until_parked();
    let focused = cx.update(|window, cx| second.focus_handle(cx).is_focused(window));
    assert!(focused, "a focus handle given to track_focus must be a tab stop");
}

#[gpui::test]
fn a_select_opens_moves_and_chooses_with_the_keyboard(cx: &mut TestAppContext) {
    setup(cx, Lang::En);
    let chosen = log();
    let c = chosen.clone();
    let select = Rc::new(RefCell::new(None::<Entity<Select>>));
    let slot = select.clone();
    let (_, cx) = window(cx, move |window, cx| {
        let entity = slot
            .borrow_mut()
            .get_or_insert_with(|| {
                let options = ["System", "Dark", "Light"]
                    .map(|l| SelectOption::new(l.to_lowercase(), Text::data(l)))
                    .to_vec();
                let entity =
                    cx.new(|cx| Select::new("theme", Text::data("Theme"), options, Some("dark".into()), cx));
                let c = c.clone();
                cx.subscribe(&entity, move |_, _, e: &SelectChanged, _| {
                    c.borrow_mut().push(e.0.to_string());
                })
                .detach();
                window.focus(&entity.focus_handle(cx), cx);
                entity
            })
            .clone();
        entity.into_any_element()
    });
    let tree = Tree::capture(cx);
    let combo = tree.find(Role::ComboBox, "Theme").cloned();
    assert_eq!(
        combo.map(|n| n.aria["value"].clone()),
        Some(serde_json::json!("Dark"))
    );
    testing::keys(cx, "down");
    assert!(Tree::capture(cx).find(Role::ListBox, "Theme").is_some(), "opened");
    testing::keys(cx, "down enter");
    assert_eq!(*chosen.borrow(), ["light"]);
    assert!(Tree::capture(cx).find(Role::ListBox, "Theme").is_none(), "closed");
    // Closed, a letter chooses directly.
    testing::keys(cx, "s");
    assert_eq!(*chosen.borrow(), ["light", "system"]);
}

#[gpui::test]
fn a_menu_runs_the_highlighted_item_and_closes_on_escape(cx: &mut TestAppContext) {
    setup(cx, Lang::En);
    let chosen = log();
    let c = chosen.clone();
    let slot = Rc::new(RefCell::new(None::<Entity<Menu>>));
    let s = slot.clone();
    let (_, cx) = window(cx, move |_, cx| {
        let menu = s
            .borrow_mut()
            .get_or_insert_with(|| {
                let entries = vec![
                    MenuItem::new("open", Text::data("Open")).into(),
                    MenuEntry::Separator,
                    MenuItem::new("rename", Text::data("Rename"))
                        .disabled(true)
                        .into(),
                    MenuItem::new("delete", Text::data("Delete")).danger().into(),
                ];
                let menu = cx.new(|cx| Menu::new(Text::data("Actions"), entries, cx));
                let c = c.clone();
                cx.subscribe(&menu, move |_, _, e: &MenuChosen, _| {
                    c.borrow_mut().push(e.0.to_string());
                })
                .detach();
                menu
            })
            .clone();
        menu.into_any_element()
    });
    let menu = slot.borrow().clone().unwrap();
    menu.update_in(cx, |m, window, cx| m.open_below(true, window, cx));
    cx.run_until_parked();
    let tree = Tree::capture(cx);
    assert!(tree.find(Role::Menu, "Actions").is_some());
    assert_eq!(tree.names(Role::MenuItem), ["Open", "Rename", "Delete"]);
    testing::keys(cx, "down enter");
    assert_eq!(*chosen.borrow(), ["delete"], "the disabled item is skipped");
    menu.update_in(cx, |m, window, cx| m.open_below(true, window, cx));
    testing::keys(cx, "escape");
    assert!(!menu.read_with(cx, |m, _| m.is_open()));
}

#[gpui::test]
fn a_confirmation_needs_the_typed_text_and_cancels_on_escape(cx: &mut TestAppContext) {
    setup(cx, Lang::En);
    let outcomes = Rc::new(RefCell::new(Vec::<ConfirmOutcome>::new()));
    let slot = Rc::new(RefCell::new(None::<Entity<ConfirmDialog>>));
    let (s, o) = (slot.clone(), outcomes.clone());
    let (_, cx) = window(cx, move |window, cx| {
        let dialog = s
            .borrow_mut()
            .get_or_insert_with(|| {
                let mut spec = Confirmation::new(Text::data("Delete the branch?"), Text::data("Delete"));
                spec.confirmation_text = Some("main".into());
                let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
                let o = o.clone();
                cx.subscribe(&dialog, move |_, _, e: &ConfirmOutcome, _| {
                    o.borrow_mut().push(*e);
                })
                .detach();
                dialog
            })
            .clone();
        dialog.into_any_element()
    });
    let tree = Tree::capture(cx);
    assert!(tree.find(Role::Dialog, "Delete the branch?").is_some());
    // Blocked until the text is typed.
    assert!(testing::click(cx, Role::Button, "Delete"));
    assert!(outcomes.borrow().is_empty());
    let dialog = slot.borrow().clone().unwrap();
    assert!(dialog.read_with(cx, |d, _| d.blocked()));
    testing::keys(cx, "shift-tab");
    cx.simulate_input("main");
    cx.run_until_parked();
    assert!(!dialog.read_with(cx, |d, _| d.blocked()));
    testing::keys(cx, "escape");
    assert_eq!(*outcomes.borrow(), [ConfirmOutcome::Cancelled]);
}

#[gpui::test]
fn the_two_checkboxes_of_a_confirmation_are_apart(cx: &mut TestAppContext) {
    setup(cx, Lang::En);
    let slot = Rc::new(RefCell::new(None::<Entity<ConfirmDialog>>));
    let s = slot.clone();
    let (_, cx) = window(cx, move |window, cx| {
        s.borrow_mut()
            .get_or_insert_with(|| {
                let mut spec = Confirmation::new(Text::data("Remove?"), Text::data("Remove"));
                spec.option = Some((Text::data("First"), true));
                spec.other = Some((Text::data("Second"), false));
                cx.new(|cx| ConfirmDialog::new(spec, window, cx))
            })
            .clone()
            .into_any_element()
    });
    let dialog = slot.borrow().clone().unwrap();
    let state = |cx: &VisualTestContext| dialog.read_with(cx, |d, _| (d.option_checked(), d.other_checked()));
    assert_eq!(state(cx), (true, false));
    assert!(testing::click(cx, Role::CheckBox, "Second"));
    assert_eq!(state(cx), (true, true));
    assert!(testing::click(cx, Role::CheckBox, "First"));
    assert_eq!(state(cx), (false, true));
}

#[gpui::test]
fn escape_clears_a_search_then_lets_the_key_through(cx: &mut TestAppContext) {
    setup(cx, Lang::En);
    let slot = Rc::new(RefCell::new(None::<Entity<SearchInput>>));
    let s = slot.clone();
    let (_, cx) = window(cx, move |window, cx| {
        s.borrow_mut()
            .get_or_insert_with(|| {
                let search = cx.new(|cx| SearchInput::new(Text::data("Search"), Text::data(""), window, cx));
                window.focus(&search.focus_handle(cx), cx);
                search
            })
            .clone()
            .into_any_element()
    });
    cx.simulate_input("zed");
    cx.run_until_parked();
    let search = slot.borrow().clone().unwrap();
    assert_eq!(search.read_with(cx, |s, cx| s.text(cx).to_string()), "zed");
    assert!(Tree::capture(cx).find(Role::Button, "Clear search").is_some());
    testing::keys(cx, "escape");
    assert_eq!(search.read_with(cx, |s, cx| s.text(cx).to_string()), "");
}

#[gpui::test]
fn tabs_move_with_the_arrows_and_a_tab_bar_closes_with_delete(cx: &mut TestAppContext) {
    use crate::navigation::{TabBar, TabBarItem, TabItem, Tabs};
    setup(cx, Lang::En);
    let state = Rc::new(RefCell::new((
        SharedString::from("general"),
        Vec::<String>::new(),
    )));
    let s = state.clone();
    let (_, cx) = window(cx, move |_, _| {
        let (value, closed) = s.borrow().clone();
        let (a, b) = (s.clone(), s.clone());
        let items = ["general", "appearance", "git"]
            .map(|v| TabItem::new(v, Text::data(v)))
            .to_vec();
        let bar: Vec<TabBarItem> = ["one", "two"]
            .into_iter()
            .filter(|id| !closed.iter().any(|c| c == id))
            .map(|id| TabBarItem::new(id, Text::data(id)))
            .collect();
        div()
            .child(
                Tabs::new("tabs", Text::data("Settings"), items, value)
                    .on_select(move |v, _, _| a.borrow_mut().0 = v.clone()),
            )
            .child(
                TabBar::new("bar", Text::data("Terminals"), bar)
                    .active(Some("one".into()))
                    .on_close(move |id, _, _| b.borrow_mut().1.push(id.to_string())),
            )
            .into_any_element()
    });
    let tree = Tree::capture(cx);
    assert!(tree.find(Role::TabList, "Settings").is_some());
    assert!(testing::click(cx, Role::Tab, "general"));
    testing::keys(cx, "left");
    assert_eq!(state.borrow().0, "git", "wraps to the last tab");
    assert!(Tree::capture(cx).find(Role::Button, "Close one").is_some());
    assert!(testing::click(cx, Role::Tab, "one"));
    testing::keys(cx, "delete");
    assert_eq!(state.borrow().1, ["one"]);
}

#[gpui::test]
fn a_separator_resizes_and_collapses_its_panel_from_the_keyboard(cx: &mut TestAppContext) {
    use crate::splitter::{PanelSide, PanelState, Splitter};
    setup(cx, Lang::En);
    let panel = cx.update(|cx| cx.new(|_| PanelState::new(200.0, 160.0, 400.0).collapsible(0.0, false)));
    let p = panel.clone();
    let (_, cx) = window(cx, move |_, _| {
        Splitter::new(
            "split",
            gpui::Axis::Horizontal,
            PanelSide::Start,
            &p,
            Text::data("Sidebar"),
            div(),
            div(),
        )
        .into_any_element()
    });
    assert!(Tree::capture(cx).find(Role::Splitter, "Sidebar").is_some());
    testing::keys(cx, "tab right right");
    assert!((panel.read_with(cx, |p, _| p.shown()) - 232.0).abs() < f32::EPSILON);
    testing::keys(cx, "enter");
    assert!(panel.read_with(cx, |p, _| p.is_collapsed()));
}

#[gpui::test]
fn a_tree_is_walked_with_the_arrows(cx: &mut TestAppContext) {
    use crate::tree::{TreeActivated, TreeItem, TreeView};
    setup(cx, Lang::En);
    let activated = log();
    let a = activated.clone();
    let slot = Rc::new(RefCell::new(None::<Entity<TreeView>>));
    let s = slot.clone();
    let (_, cx) = window(cx, move |window, cx| {
        s.borrow_mut()
            .get_or_insert_with(|| {
                let roots = vec![
                    TreeItem::branch(
                        "src",
                        Text::data("src"),
                        vec![TreeItem::leaf("src/lib.rs", Text::data("lib.rs"))],
                    ),
                    TreeItem::leaf("README.md", Text::data("README.md")),
                ];
                let tree = cx.new(|cx| TreeView::new(Text::data("Files"), roots, cx));
                let a = a.clone();
                cx.subscribe(&tree, move |_, _, e: &TreeActivated, _| {
                    a.borrow_mut().push(e.0.to_string());
                })
                .detach();
                window.focus(&tree.focus_handle(cx), cx);
                tree
            })
            .clone()
            .into_any_element()
    });
    assert_eq!(Tree::capture(cx).names(Role::TreeItem), ["src", "README.md"]);
    testing::keys(cx, "right");
    assert_eq!(
        Tree::capture(cx).names(Role::TreeItem),
        ["src", "lib.rs", "README.md"]
    );
    testing::keys(cx, "right enter");
    assert_eq!(*activated.borrow(), ["src/lib.rs"]);
    testing::keys(cx, "left left");
    assert_eq!(
        Tree::capture(cx).names(Role::TreeItem),
        ["src", "README.md"],
        "back to the parent, then closed"
    );
}

#[gpui::test]
fn a_data_list_sorts_selects_and_activates(cx: &mut TestAppContext) {
    use crate::data::{Column, DataList, RowActivated, SelectionChanged, SortKey};
    setup(cx, Lang::En);
    let events = log();
    let ev = events.clone();
    let slot = Rc::new(RefCell::new(None::<Entity<DataList<(&'static str, i64)>>>));
    let s = slot.clone();
    let (_, cx) = window(cx, move |window, cx| {
        s.borrow_mut()
            .get_or_insert_with(|| {
                let columns = vec![
                    Column::new("name", Text::data("Name"), 160.0, |r: &(&str, i64), _, _| {
                        div().child(r.0).into_any_element()
                    })
                    .sort_by(|r| SortKey::from(r.0)),
                    Column::new("size", Text::data("Size"), 80.0, |r: &(&str, i64), _, _| {
                        div().child(r.1.to_string()).into_any_element()
                    })
                    .sort_by(|r| SortKey::from(r.1))
                    .align_end(),
                ];
                let list = cx.new(|cx| {
                    let mut list = DataList::new(Text::data("Projects"), columns, |r| r.0.into(), cx)
                        .sorted_by("name", true);
                    list.set_rows(vec![("nexora", 3), ("api", 10), ("Web", 1)], cx);
                    list
                });
                let (a, b) = (ev.clone(), ev.clone());
                cx.subscribe(&list, move |_, _, e: &SelectionChanged, _| {
                    let mut ids: Vec<_> = e.0.iter().map(ToString::to_string).collect();
                    ids.sort();
                    a.borrow_mut().push(format!("selected {}", ids.join(",")));
                })
                .detach();
                cx.subscribe(&list, move |_, _, e: &RowActivated, _| {
                    b.borrow_mut().push(format!("open {}", e.0));
                })
                .detach();
                window.focus(&list.focus_handle(cx), cx);
                list
            })
            .clone()
            .into_any_element()
    });
    let list = slot.borrow().clone().unwrap();
    let names =
        |cx: &mut VisualTestContext| list.read_with(cx, |l, _| l.shown().map(|r| r.0).collect::<Vec<_>>());
    assert_eq!(names(cx), ["api", "nexora", "Web"], "case ignored");
    assert!(Tree::capture(cx).find(Role::Grid, "Projects").is_some());
    assert!(testing::click(cx, Role::ColumnHeader, "Size"));
    assert_eq!(names(cx), ["Web", "nexora", "api"]);
    assert!(testing::click(cx, Role::ColumnHeader, "Size"));
    assert_eq!(names(cx), ["api", "nexora", "Web"], "descending");
    testing::keys(cx, "down shift-down enter");
    assert_eq!(
        *events.borrow(),
        ["selected nexora", "selected Web,nexora", "open Web"]
    );
    testing::keys(cx, "ctrl-a");
    assert_eq!(
        events.borrow().last().map(String::as_str),
        Some("selected Web,api,nexora")
    );
}

#[gpui::test]
fn a_relative_time_reads_the_full_date(cx: &mut TestAppContext) {
    use crate::data::RelativeTime;
    setup(cx, Lang::En);
    let (_, cx) = window(cx, |_, _| {
        RelativeTime::new("t", 1_700_000_000_000)
            .now(1_700_000_000_000 + 3 * 60_000)
            .into_any_element()
    });
    let tree = Tree::capture(cx);
    assert_eq!(tree.names(Role::Time).len(), 1);
    assert!(
        tree.names(Role::Time)[0].contains("2023"),
        "{:?}",
        tree.names(Role::Time)
    );
}

#[gpui::test]
fn a_code_block_is_coloured_and_copied(cx: &mut TestAppContext) {
    use crate::code::CodeBlock;
    setup(cx, Lang::Fr);
    let block = cx.update(|cx| cx.new(|cx| CodeBlock::new("fn main() {}\n", "rust", cx).line_numbers(1)));
    let b = block.clone();
    let (_, cx) = window(cx, move |_, _| b.clone().into_any_element());
    assert!(block.read_with(cx, |b, _| b.is_coloured()));
    assert!(testing::click(cx, Role::Button, "Copier le code"));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text())),
        Some("fn main() {}\n".to_string())
    );
    assert!(Tree::capture(cx).find(Role::Button, "Copié").is_some());
}

#[gpui::test]
fn markdown_code_blocks_become_coloured_blocks(cx: &mut TestAppContext) {
    use crate::markdown::Markdown;
    setup(cx, Lang::En);
    let opened = log();
    let o = opened.clone();
    let doc = cx.update(|cx| {
        cx.new(|cx| {
            Markdown::new("# Readme\n\n```go\nfunc main() {}\n```\n", cx)
                .on_link(move |url, _, _| o.borrow_mut().push(url.to_string()))
        })
    });
    let d = doc.clone();
    let (_, cx) = window(cx, move |_, _| d.clone().into_any_element());
    assert_eq!(doc.read_with(cx, |d, _| d.blocks().len()), 2);
    assert!(
        Tree::capture(cx).find(Role::Button, "Copy the code").is_some(),
        "the code block is drawn"
    );
    assert!(opened.borrow().is_empty());
}

#[gpui::test]
fn a_labelled_tech_icon_reads_the_technology_name(cx: &mut TestAppContext) {
    use crate::tech_icon::TechIcon;
    setup(cx, Lang::Fr);
    let (_, cx) = window(cx, |_, _| {
        div()
            .child(TechIcon::new("go").labelled())
            .child(TechIcon::new("rust").labelled())
            .child(TechIcon::new("node"))
            .into_any_element()
    });
    let tree = Tree::capture(cx);
    assert_eq!(
        tree.names(Role::Image),
        ["Go", "Rust"],
        "proper nouns, not translated; decorative otherwise"
    );
}

#[gpui::test]
fn a_text_area_keeps_its_lines(cx: &mut TestAppContext) {
    use crate::input::TextField;
    setup(cx, Lang::En);
    let slot = Rc::new(RefCell::new(None::<Entity<TextField>>));
    let s = slot.clone();
    let (_, cx) = window(cx, move |window, cx| {
        s.borrow_mut()
            .get_or_insert_with(|| {
                let area =
                    cx.new(|cx| TextField::multiline(Text::data("Message"), Text::data(""), 4, window, cx));
                window.focus(&area.focus_handle(cx), cx);
                area
            })
            .clone()
            .into_any_element()
    });
    cx.simulate_input("fix: x");
    testing::keys(cx, "enter enter");
    cx.simulate_input("body");
    let area = slot.borrow().clone().unwrap();
    assert_eq!(
        area.read_with(cx, |a, cx| a.text(cx).to_string()),
        "fix: x\n\nbody"
    );
    assert!(
        Tree::capture(cx)
            .find(Role::MultilineTextInput, "Message")
            .is_some()
    );
}

#[gpui::test]
fn a_field_follows_a_change_of_language(cx: &mut TestAppContext) {
    use crate::input::SearchInput;
    setup(cx, Lang::En);
    let (_, cx) = window(cx, |window, cx| {
        cx.new(|cx| SearchInput::new(msg!("dev-gallery-search"), msg!("dev-gallery-search"), window, cx))
            .into_any_element()
    });
    assert!(Tree::capture(cx).find(Role::TextInput, "Search").is_some());
    cx.update(|_, cx| nexora_ui::i18n::set_language(Lang::Fr, cx));
    cx.run_until_parked();
    assert!(Tree::capture(cx).find(Role::TextInput, "Rechercher").is_some());
}

#[gpui::test]
fn an_accordion_keeps_one_section_open(cx: &mut TestAppContext) {
    setup(cx, Lang::En);
    let open = Rc::new(RefCell::new(None::<SharedString>));
    let state = open.clone();
    let (_, cx) = window(cx, move |_, _| {
        let change = state.clone();
        Accordion::new("faq", Text::data("Questions"), state.borrow().clone())
            .section(
                "a",
                Text::data("First"),
                Button::new("in-a", Text::data("Inside A")),
            )
            .section(
                "b",
                Text::data("Second"),
                Button::new("in-b", Text::data("Inside B")),
            )
            .on_change(move |id, window, _| {
                *change.borrow_mut() = id;
                window.refresh();
            })
            .into_any_element()
    });
    assert!(Tree::capture(cx).find(Role::Button, "Inside A").is_none());
    assert!(testing::click(cx, Role::Button, "First"));
    assert!(Tree::capture(cx).find(Role::Button, "Inside A").is_some());
    assert!(testing::click(cx, Role::Button, "Second"));
    let tree = Tree::capture(cx);
    assert!(tree.find(Role::Button, "Inside A").is_none());
    assert!(tree.find(Role::Button, "Inside B").is_some());
    assert!(testing::click(cx, Role::Button, "Second"));
    assert_eq!(*open.borrow(), None);
}

#[gpui::test]
fn a_popover_closes_with_escape_and_a_click_elsewhere(cx: &mut TestAppContext) {
    setup(cx, Lang::En);
    let popover = Rc::new(RefCell::new(None::<Entity<Popover>>));
    let made = popover.clone();
    let (_, cx) = window(cx, move |_, cx| {
        let popover = made
            .borrow_mut()
            .get_or_insert_with(|| {
                cx.new(|cx| {
                    Popover::new(
                        Text::data("Filters"),
                        |_, _| Button::new("apply", Text::data("Apply")).into_any_element(),
                        cx,
                    )
                })
            })
            .clone();
        let toggled = popover.clone();
        div()
            .size_full()
            .child(
                Button::new("open", Text::data("Open"))
                    .on_click(move |_, window, cx| toggled.update(cx, |p, cx| p.toggle(window, cx))),
            )
            .child(popover)
            .into_any_element()
    });
    let is_open = |cx: &mut VisualTestContext| {
        let p = popover.borrow().clone().unwrap();
        cx.update(|_, cx| p.read(cx).is_open())
    };
    assert!(testing::click(cx, Role::Button, "Open"));
    assert!(is_open(cx));
    assert!(testing::click(cx, Role::Button, "Apply"), "its content is live");
    assert!(is_open(cx));
    testing::keys(cx, "escape");
    assert!(!is_open(cx));
    assert!(testing::click(cx, Role::Button, "Open"));
    cx.simulate_click(
        gpui::point(gpui::px(600.0), gpui::px(500.0)),
        gpui::Modifiers::default(),
    );
    assert!(!is_open(cx));
}
