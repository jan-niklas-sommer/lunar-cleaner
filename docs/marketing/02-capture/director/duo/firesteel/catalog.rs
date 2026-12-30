//! The shop owner receives the same Pause and button activations as a local player.
//! No call to purchase, equip, wallet, receipt constructors or hidden menu state.
use super::*;
use crate::cozy_menu::{Action, BookData, FieldState, ForestBookAccess, ForestBookIntent, Page};
use bevy::{ui::InteractionDisabled, ui_widgets::Activate};

fn click(world: &mut World, key: Action) -> Check<bool> {
    let mut q = world.query_filtered::<(Entity, &Action, &InheritedVisibility), Without<InteractionDisabled>>();
    let mut matches = q.iter(world).filter(|(_, action, visible)| **action == key && visible.get());
    let Some((entity, _, _)) = matches.next() else { return Ok(false); };
    if matches.next().is_some() { return Err("ambiguous_button"); }
    world.trigger(Activate { entity });
    Ok(true)
}

fn printed(world: &mut World, value: &str) -> bool {
    world.query::<(&Text, &InheritedVisibility)>().iter(world)
        .any(|(line, visible)| visible.get() && line.0 == value)
}

#[derive(Clone, Copy, PartialEq)]
enum Stage { Pause, Browse, Review, Receipt }

pub(super) struct Order {
    index: usize,
    cost: f64,
    balance: f64,
    spent: f64,
    area: f64,
    stage: Stage,
    wait: f64,
    next_pages: usize,
}

impl Order {
    pub(super) fn open(world: &mut World, clock: u64) -> Check<Self> {
        let play = world.resource::<NativeSessionPlay>();
        let e = play.bridge.economy().ok_or("host_catalogue_missing")?;
        let (index, item) = e.tools().iter().enumerate().find(|(_, t)| t.id == TOOL)
            .ok_or("no_firesteel")?;
        if play.bridge.role() != SessionRole::Host || e.sandbox() || e.selected().id != "atem"
            || e.is_owned(index) || !item.supported || !item.price.is_finite() || item.price <= 0. {
            return Err("not_fresh_paid_workbench");
        }
        let order = Self {
            index, cost: item.price, balance: e.balance(), spent: e.persistence_terms().2,
            area: e.area(), stage: Stage::Pause, wait: 0.40, next_pages: 0,
        };
        println!("DUO WORKBENCH clock={clock} item={TOOL} cost={:.9} balance={:.9} area_m2={:.9}",
            order.cost, order.balance, order.area);
        if !order.balance.is_finite() || order.balance < order.cost { return Err("not_enough_earned"); }
        world.write_message(ForestBookIntent::Pause);
        Ok(order)
    }

    /// The original game handles every transaction, including rejection. A rejected
    /// order ends the take. Never click twice or attempt a different product.
    pub(super) fn tick(&mut self, world: &mut World, clock: u64, dt: f64) -> Check<bool> {
        self.wait -= dt;
        if self.wait > 0. || world.resource::<ForestBookAccess>().busy { return Ok(false); }
        let book = world.resource::<FieldState>();
        if book.is_hidden() { return Ok(false); }
        let page = book.page;
        match self.stage {
            Stage::Pause => {
                if page == Page::Pause && click(world, Action::Shelf)? {
                    self.stage = Stage::Browse;
                    self.wait = 0.45;
                }
            }
            Stage::Browse | Stage::Review => {
                if page != Page::Shop { return Ok(false); }
                let catalog = &world.resource::<BookData>().catalog;
                let count = catalog.len();
                let Some(item) = catalog.iter().find(|item| item.id == TOOL) else { return Ok(false); };
                if !item.available { return Err("offer_disabled"); }
                let title = native_language::selected(world).equipment_name(&item.id, &item.name);
                let label = item.price_label.clone();
                let selected = printed(world, &title) && printed(world, &label);
                if self.stage == Stage::Review {
                    if !selected { return Err("review_changed"); }
                    if click(world, Action::Order)? {
                        println!("DUO ORDER clock={clock} item={TOOL} catalog_visible=true");
                        self.stage = Stage::Receipt;
                        self.wait = 0.72;
                    }
                } else if selected {
                    println!("DUO REVIEW clock={clock} item={TOOL} cost={:.9} title_visible=true price_visible=true",
                        self.cost);
                    self.stage = Stage::Review;
                    self.wait = 1.25;
                } else if self.next_pages >= count {
                    return Err("no_visible_offer");
                } else if click(world, Action::Browse)? {
                    self.next_pages += 1;
                    self.wait = 0.30;
                }
            }
            Stage::Receipt => {
                if page != Page::Pause { return Ok(false); }
                let p = world.resource::<NativeSessionPlay>();
                let e = p.bridge.economy().ok_or("wallet_unavailable")?;
                let debit = e.persistence_terms().2 - self.spent;
                let balance = e.balance();
                let area = e.area();
                let source = p.bridge.source_sequence().ok_or("missing_receipt_frontier")?;
                if !e.is_owned(self.index) || e.selected_index() != self.index || e.selected().id != TOOL
                    || !debit.is_finite() || !balance.is_finite() || !area.is_finite()
                    || (debit - self.cost).abs() > 1e-7
                    || (self.balance - balance - debit).abs() > 1e-7
                    || (self.area - area).abs() > 1e-7 {
                    return Err("purchase_unconfirmed");
                }
                if click(world, Action::Resume)? {
                    println!("DUO PURCHASE clock={clock} item={TOOL} index={} cost={:.9} debit={debit:.9} before={:.9} balance={balance:.9} area_m2={area:.9} source={source} owned=true selected=true",
                        self.index, self.cost, self.balance);
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}
