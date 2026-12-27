//! Native Cozy fieldbook for E197. Mount only inside the existing local
//! developer settings route and existing tab group. It has no second modal,
//! camera, keyboard injector, transport or game-action producer.
use crate::{
    dev::live_balance::{
        self, ConfirmedView, EditableValue, LiveBalance, LiveKey, Operation, Token,
    },
    input::InputMode,
    menu::{
        theme::{self, ButtonStyle, TypeRole},
        widgets::{UiSignal, UiSignals, WidgetKey},
    },
    preferences::{LocalLanguage, Preferences},
    session::{GameState, Role},
};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    input_focus::{FocusCause, InputFocus, tab_navigation::TabIndex},
    prelude::*,
    text::{EditableText, TextCursorStyle},
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button, TextInput},
};
use std::collections::{BTreeMap, VecDeque};

const PAPER: Color = Color::srgb_u8(255, 241, 207);
const INK: Color = Color::srgb_u8(23, 61, 66);
const MINT: Color = Color::srgb_u8(213, 232, 217);
const APRICOT: Color = Color::srgb_u8(245, 178, 114);
const RUST: Color = Color::srgb_u8(131, 57, 38);

/// The central E161 authority adapter is the only consumer of queued host
/// proposals; callers must return its actual established revision and tick.
/// No public UI default is allowed to create an authority.
pub type ReadRevision = fn(&World) -> Option<(u64, u64)>;
pub type QueueConfirmed =
    fn(&mut World, &crate::menu::freeplay_rules::HostRuleProposal) -> Result<(u64, u64), String>;
#[derive(Resource, Clone, Copy)]
pub struct AuthorityBridge {
    pub read: ReadRevision,
    pub queue: QueueConfirmed,
}

#[derive(Component)]
struct PanelRoot;
#[derive(Component, Clone, Copy)]
struct Field(LiveKey);
#[derive(Component, Clone, Copy)]
enum Action {
    Stage,
    Confirm,
    Discard,
    Rollback,
    Export,
    Step(LiveKey, i8),
}
#[derive(Clone, Debug)]
enum Intent {
    Stage(BTreeMap<LiveKey, String>),
    Confirm(Token),
    Discard,
    Rollback,
    Export,
}
#[derive(Resource, Default)]
struct UiQueue(VecDeque<Intent>);
#[derive(Resource, Default)]
pub struct PanelModel {
    language: LocalLanguage,
    confirmed: Option<ConfirmedView>,
    guest: bool,
    pending: bool,
    preview: Option<live_balance::Preview>,
    error: Option<String>,
    status: Option<String>,
    journal: Vec<live_balance::JournalEntry>,
    rollback: bool,
    dirty: bool,
    was_mounted: bool,
    stamp: Option<(u64, u64, u64, Role)>,
    raw_draft: BTreeMap<LiveKey, String>,
}
impl PanelModel {
    fn mark(&mut self) {
        self.dirty = true;
    }
}
pub fn mount(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        PanelRoot,
        Node {
            width: percent(100.),
            min_width: px(0.),
            flex_direction: FlexDirection::Column,
            row_gap: px(10.),
            ..default()
        },
    ));
}
/// Only show native entry if the explicit and leased E197 test world really
/// has the shared authority revision for its actual current installed rules.
pub fn available(world: &World) -> bool {
    let Some(bridge) = world.get_resource::<AuthorityBridge>() else {
        return false;
    };
    let Some((revision, tick)) = (bridge.read)(world) else {
        return false;
    };
    live_balance::confirmed_view(world, revision, tick).is_ok()
}
pub fn install_with(app: &mut App, bridge: AuthorityBridge) {
    app.insert_resource(bridge)
        .init_resource::<LiveBalance>()
        .init_resource::<PanelModel>()
        .init_resource::<UiQueue>()
        .add_observer(activate)
        .add_systems(Update, (process, refresh, render).chain());
}
fn authoritative_read(world: &World) -> Option<(u64, u64)> {
    crate::session::rules::revision_head(world).map(|h| (h.revision, h.effective_tick))
}
fn authoritative_queue(
    world: &mut World,
    p: &crate::menu::freeplay_rules::HostRuleProposal,
) -> Result<(u64, u64), String> {
    let receipt = crate::session::rules::queue_confirmed(world, p)?;
    Ok((receipt.revision, receipt.effective_tick))
}
/// Registration in the existing gated development entry point only.
pub fn install(app: &mut App) {
    install_with(
        app,
        AuthorityBridge {
            read: authoritative_read,
            queue: authoritative_queue,
        },
    );
}
fn row() -> Node {
    Node {
        width: percent(100.),
        min_width: px(0.),
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        column_gap: px(8.),
        row_gap: px(5.),
        ..default()
    }
}
fn card() -> (Node, BackgroundColor, BorderColor) {
    (
        Node {
            width: percent(100.),
            min_width: px(0.),
            flex_direction: FlexDirection::Column,
            row_gap: px(7.),
            padding: px(11.).all(),
            border: px(1.).all(),
            border_radius: BorderRadius::all(px(7.)),
            ..default()
        },
        BackgroundColor(PAPER),
        BorderColor::all(INK),
    )
}
fn text(p: &mut ChildSpawnerCommands, s: impl Into<String>, role: TypeRole) {
    theme::label_color(p, s, role, INK)
}
fn button(
    p: &mut ChildSpawnerCommands,
    name: &str,
    a: Action,
    key: &str,
    disabled: bool,
    primary: bool,
    focus_key: Option<&str>,
    focus_out: &mut Option<Entity>,
) {
    let style = if primary {
        ButtonStyle::Primary
    } else {
        ButtonStyle::Secondary
    };
    let key = format!("e197:{key}");
    let mut e = p.spawn((
        Button,
        TabIndex(0),
        WidgetKey(key.clone()),
        a,
        theme::button_node(style),
    ));
    if disabled {
        e.insert(InteractionDisabled);
    }
    if !disabled && focus_key == Some(key.as_str()) {
        *focus_out = Some(e.id())
    }
    e.with_children(|c| theme::button_content(c, name, None, style));
}
fn exact(v: f64, l: LocalLanguage) -> String {
    let s = v.to_string();
    if l == LocalLanguage::De {
        s.replace('.', ",")
    } else {
        s
    }
}
fn parse(s: &str) -> Result<f64, String> {
    let s = s.trim();
    if s.is_empty()
        || s.len() > 32
        || s.contains(',') && s.contains('.')
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b',' | b'+' | b'-' | b'e' | b'E'))
    {
        return Err("invalid decimal number".into());
    }
    let v = s
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| "invalid decimal number")?;
    v.is_finite()
        .then_some(v)
        .ok_or("non-finite parameter".into())
}
fn field(
    p: &mut ChildSpawnerCommands,
    v: EditableValue,
    l: LocalLanguage,
    raw: Option<&str>,
    focus_key: Option<&str>,
    focus_out: &mut Option<Entity>,
) {
    let key = format!("e197:value:{}", v.key.key());
    let value = raw.map(str::to_owned).unwrap_or_else(|| exact(v.value, l));
    let e = p.spawn((
        Field(v.key),
        TextInput,
        EditableText {
            max_characters: Some(32),
            ..EditableText::new(&value)
        },
        TextCursorStyle::default(),
        TextLayout::no_wrap(),
        TextFont::from_font_size(17.),
        TextColor(INK),
        TypeRole::Metric,
        WidgetKey(key.clone()),
        TabIndex(0),
        Node {
            min_width: px(110.),
            max_width: px(180.),
            min_height: px(40.),
            flex_grow: 1.,
            border: UiRect::all(px(2.)),
            padding: px(7.).all(),
            overflow: Overflow::clip_x(),
            border_radius: BorderRadius::all(px(5.)),
            ..default()
        },
        BorderColor::all(INK),
        BackgroundColor(MINT),
    ));
    if focus_key == Some(key.as_str()) {
        *focus_out = Some(e.id())
    }
}
fn activate(
    event: On<Activate>,
    actions: Query<&Action, Without<InteractionDisabled>>,
    roots: Query<(), With<PanelRoot>>,
    mut fields: Query<(&Field, &mut EditableText)>,
    mut queue: ResMut<UiQueue>,
    model: Res<PanelModel>,
    mut signals: Option<ResMut<UiSignals>>,
    input: Option<Res<InputMode>>,
) {
    if roots.is_empty()
        || input.as_deref() != Some(&InputMode::Menu)
        || model.guest
        || model.pending
    {
        return;
    }
    let Ok(a) = actions.get(event.entity) else {
        return;
    };
    if let Action::Step(key, sign) = *a {
        let Some(v) = model
            .confirmed
            .as_ref()
            .and_then(|c| c.values.iter().find(|p| p.key == key))
        else {
            return;
        };
        if let Some((_, mut value)) = fields.iter_mut().find(|(f, _)| f.0 == key) {
            let base = parse(&value.value().to_string())
                .unwrap_or(v.value)
                .clamp(v.min, v.max);
            // Controller +/- uses a bounded useful relative step; it never
            // bypasses the normal exact typed preview.
            let step = (base.abs() * 0.1).max((v.max - v.min) * 0.0001).max(0.001);
            let next = (base + step * f64::from(sign)).clamp(v.min, v.max);
            *value = EditableText {
                max_characters: Some(32),
                ..EditableText::new(&exact(next, model.language))
            };
            if let Some(s) = signals.as_mut() {
                s.emit(UiSignal::Activate)
            }
        }
        return;
    }
    if queue.0.len() >= 8 {
        return;
    }
    let intent = match *a {
        Action::Stage => Intent::Stage(
            fields
                .iter_mut()
                .map(|(f, value)| (f.0, value.value().to_string()))
                .collect(),
        ),
        Action::Confirm => {
            let Some(p) = model.preview.as_ref() else {
                return;
            };
            Intent::Confirm(p.token)
        }
        Action::Discard => Intent::Discard,
        Action::Rollback => Intent::Rollback,
        Action::Export => Intent::Export,
        Action::Step(..) => unreachable!(),
    };
    queue.0.push_back(intent);
    if let Some(s) = signals.as_mut() {
        s.emit(UiSignal::Activate)
    }
}
fn mounted(world: &mut World) -> bool {
    world
        .query_filtered::<Entity, With<PanelRoot>>()
        .iter(world)
        .next()
        .is_some()
}
fn process(world: &mut World) {
    let closed = !mounted(world)
        || world.get_resource::<InputMode>() != Some(&InputMode::Menu)
        || world
            .get_resource::<State<GameState>>()
            .is_none_or(|s| *s.get() != GameState::Playing);
    let events = std::mem::take(&mut world.resource_mut::<UiQueue>().0);
    if closed {
        if world.resource::<PanelModel>().was_mounted {
            world.resource_mut::<LiveBalance>().cancel_preview();
        }
        return;
    }
    if events.is_empty() {
        return;
    }
    let bridge = *world.resource::<AuthorityBridge>();
    for a in events {
        let result =
            world.resource_scope(|w, mut state: Mut<LiveBalance>| -> Result<String, String> {
                let (rev, _tick) =
                    (bridge.read)(w).ok_or("authoritative E161 revision unavailable")?;
                state.bind(w, rev)?;
                let l = w.resource::<PanelModel>().language;
                match a {
                    Intent::Stage(input) => {
                        w.resource_mut::<PanelModel>().raw_draft = input.clone();
                        // Reject all invalid fields at once. No staged input ever
                        // mutates the current effective rules.
                        let result = input
                            .into_iter()
                            .map(|(k, text)| {
                                parse(&text)
                                    .map(|v| (k, v))
                                    .map_err(|e| format!("{}: {e}", k.key()))
                            })
                            .collect::<Result<BTreeMap<_, _>, String>>();
                        match result {
                            Ok(edits) => {
                                state.stage(w, edits)?;
                            }
                            Err(e) => {
                                state.cancel_preview();
                                return Err(e);
                            }
                        }
                        Ok(l.text(
                            "Vorschau bereit. Noch nicht angewendet.",
                            "Preview ready. Not applied.",
                        )
                        .into())
                    }
                    Intent::Confirm(token) => {
                        state.confirm(w, token)?;
                        let req = state.scheduled().ok_or("confirmed local proposal absent")?;
                        let expected = (req.revision, req.effective_tick);
                        let proposal = req.proposal().clone();
                        match (bridge.queue)(w, &proposal) {
                            Ok(accepted) if accepted == expected => Ok(format!(
                                "{} {} / {} {}",
                                l.text("Geplant für Tick", "Scheduled for tick"),
                                accepted.1,
                                l.text("Revision", "revision"),
                                accepted.0
                            )),
                            Ok(_) => {
                                let e = "E161 authority returned unexpected revision/tick";
                                state.authority_rejected(e);
                                Err(e.into())
                            }
                            Err(e) => {
                                state.authority_rejected(e.clone());
                                Err(e)
                            }
                        }
                    }
                    Intent::Discard => {
                        state.cancel_preview();
                        w.resource_mut::<PanelModel>().raw_draft.clear();
                        Ok(l.text("Vorschau verworfen.", "Preview discarded.").into())
                    }
                    Intent::Rollback => {
                        state.stage_rollback(w)?;
                        Ok(l.text(
                            "Rücknahme in Vorschau. Kasse/Felder werden nicht zurückgesetzt.",
                            "Rollback preview. Wallet and fields are not rolled back.",
                        )
                        .into())
                    }
                    Intent::Export => {
                        let p = state.export_current(w)?;
                        Ok(format!(
                            "{} {}",
                            l.text("Lokal exportiert:", "Exported locally:"),
                            p.file_name().unwrap_or_default().to_string_lossy()
                        ))
                    }
                }
            });
        let mut m = world.resource_mut::<PanelModel>();
        match result {
            Ok(s) => {
                m.error = None;
                m.status = Some(s)
            }
            Err(e) => {
                m.error = Some(e);
                m.status = None
            }
        }
        m.mark();
    }
}

fn refresh(world: &mut World) {
    let open = mounted(world);
    let lang = world
        .get_resource::<Preferences>()
        .map_or(LocalLanguage::De, |p| p.language);
    let bridge = *world.resource::<AuthorityBridge>();
    let head = (bridge.read)(world);
    let role = world.get_resource::<Role>().copied().unwrap_or_default();
    let epoch = world
        .get_resource::<crate::session::SnapshotEpoch>()
        .map_or(0, |x| x.0);
    let tick = world
        .get_resource::<crate::planet::ice::IceWorld>()
        .and_then(|i| i.volume())
        .map_or(0, |r| r.simulation_tick);
    // Observe actual authority even if user closes the existing menu while
    // solo simulation resumes. No local auto-confirmation is possible.
    let pending = world
        .resource::<LiveBalance>()
        .scheduled()
        .map(|p| (p.revision, p.effective_tick));
    if let Some((revision, effective)) = pending {
        let same_scope = world.resource::<LiveBalance>().scope_matches(world);
        let failure = world
            .get_resource::<crate::session::rules::LastRuleFailure>()
            .and_then(|e| e.0.clone());
        let outcome = if !same_scope {
            Some(Err(
                "new session invalidated the pending live-rule proposal".into(),
            ))
        } else if let Some(failure) = failure {
            Some(Err(failure))
        } else {
            match head {
                Some(h) if h == (revision, effective) => {
                    Some(world.resource_scope(|w, mut s: Mut<LiveBalance>| {
                        s.observe_committed(w, revision, effective)
                    }))
                }
                Some((other, _)) if other >= revision || tick >= effective => Some(Err(
                    "host revision was not acknowledged at the agreed tick".into(),
                )),
                None => Some(Err("authority/world ended before confirmed revision".into())),
                _ => None,
            }
        };
        if let Some(outcome) = outcome {
            let mut m_error = None;
            if let Err(e) = outcome {
                world
                    .resource_mut::<LiveBalance>()
                    .authority_rejected(e.clone());
                m_error = Some(e)
            }
            let mut m = world.resource_mut::<PanelModel>();
            m.error = m_error;
            m.status = m.error.is_none().then(|| {
                format!(
                    "{} {}",
                    lang.text("Bestätigte Revision", "Committed revision"),
                    revision
                )
            });
            if m.error.is_none() {
                m.raw_draft.clear();
            }
            m.mark();
        }
    }
    let stamp = head.map(|(r, t)| (epoch, r, t, role));
    let changed = {
        let m = world.resource::<PanelModel>();
        m.was_mounted != open || m.language != lang || m.stamp != stamp
    };
    if !open {
        let mut m = world.resource_mut::<PanelModel>();
        if m.was_mounted {
            m.was_mounted = false;
            m.confirmed = None;
            m.preview = None;
            m.status = None;
            m.error = None;
            m.raw_draft.clear();
        }
        return;
    }
    if changed {
        let view = head.and_then(|(r, t)| live_balance::confirmed_view(world, r, t).ok());
        if role != Role::Guest && view.is_some() {
            if let Some((r, _)) = head {
                let result = world.resource_scope(|w, mut s: Mut<LiveBalance>| s.bind(w, r));
                if let Err(e) = result {
                    world.resource_mut::<PanelModel>().error = Some(e)
                }
            }
        }
        let mut m = world.resource_mut::<PanelModel>();
        if m.stamp != stamp {
            m.raw_draft.clear();
        }
        m.was_mounted = open;
        m.language = lang;
        m.stamp = stamp;
        m.guest = role == Role::Guest;
        m.confirmed = view;
        m.mark();
    }
    let (preview, pending, journal, rollback) = {
        let s = world.resource::<LiveBalance>();
        (
            s.preview().cloned(),
            s.scheduled().is_some(),
            s.journal().rev().take(6).cloned().collect::<Vec<_>>(),
            s.journal()
                .next_back()
                .is_some_and(|j| j.revision == s.revision()),
        )
    };
    let mut m = world.resource_mut::<PanelModel>();
    if m.preview.as_ref().map(|p| p.token) != preview.as_ref().map(|p| p.token)
        || m.pending != pending
        || m.journal.first().map(|j| j.revision) != journal.first().map(|j| j.revision)
    {
        m.preview = preview;
        m.pending = pending;
        m.journal = journal;
        m.rollback = rollback;
        m.mark();
    }
}
fn render(
    mut commands: Commands,
    roots: Query<(Entity, Option<&Children>), With<PanelRoot>>,
    mut model: ResMut<PanelModel>,
    mut focus: Option<ResMut<InputFocus>>,
    keys: Query<&WidgetKey>,
) {
    if roots.is_empty() {
        return;
    }
    let fresh = roots
        .iter()
        .any(|(_, children)| children.is_none_or(|c| c.is_empty()));
    if !model.dirty && !fresh {
        return;
    }
    model.dirty = false;
    let current = focus
        .as_deref()
        .and_then(InputFocus::get)
        .and_then(|e| keys.get(e).ok())
        .map(|k| k.0.clone())
        .filter(|k| k.starts_with("e197:"));
    let desired = if model.preview.is_some() {
        Some("e197:confirm")
    } else {
        current.as_deref().or(Some("e197:stage"))
    };
    let mut focus_out = None;
    let l = model.language;
    for (root, _) in &roots {
        commands.entity(root).despawn_children().with_children(|p|{
            p.spawn(card()).with_children(|c|{
                c.spawn((Node{width:percent(100.),padding:px(8.).all(),border_radius:BorderRadius::all(px(4.)),..default()},BackgroundColor(APRICOT))).with_children(|b|{
                    text(b,l.text("TESTWELT · LIVE-BALANCING","TEST WORLD · LIVE BALANCING"),TypeRole::Heading);
                });
                text(c,l.text("Nur isolierte Entwicklungswelt. Keine Erfolge oder Ranglisten. Geometrie, Seed, Materialien, Startkonto und Generator erst beim Neustart.",
                     "Isolated development world only. No achievements or rankings. Geometry, seed, materials, starting wallet and generator require a restart."),TypeRole::Caption);
                if let Some(view)=&model.confirmed{
                    text(c,format!("{} {}  |  {} {}  |  {:016x}",l.text("Revision","Revision"),view.revision,l.text("Host-Tick","Host tick"),view.effective_tick,view.profile_checksum),TypeRole::Metric);
                    if model.guest{text(c,l.text("Gast: schreibgeschützte bestätigte Hostwerte.","Guest: read-only confirmed host rules."),TypeRole::Body);}
                }else{text(c,l.text("Kein bestätigtes aktives Entwicklungsprofil.","No confirmed active development profile."),TypeRole::Caption);}
            });
            if let Some(view)=&model.confirmed{
                p.spawn(card()).with_children(|c|{
                    text(c,l.text("AKTUELLE REGELN","CURRENT RULES"),TypeRole::Overline);
                    for v in &view.values{
                        c.spawn(row()).with_children(|r|{
                            text(r,format!("{} ({}) · {}",v.key.label(l),v.unit,exact(v.value,l)),TypeRole::Body);
                            if !model.guest&&!model.pending&&model.preview.is_none(){
                                let prefix=v.key.key();
                                button(r,"−",Action::Step(v.key,-1),&format!("decrease:{prefix}"),false,false,desired,&mut focus_out);
                                field(r,*v,l,model.raw_draft.get(&v.key).map(String::as_str),desired,&mut focus_out);
                                button(r,"+",Action::Step(v.key,1),&format!("increase:{prefix}"),false,false,desired,&mut focus_out);
                                text(r,format!("[{} … {}]",exact(v.min,l),exact(v.max,l)),TypeRole::Caption);
                            }
                        });
                    }
                    if !model.guest&&!model.pending&&model.preview.is_none(){
                        c.spawn(row()).with_children(|r|{
                            button(r,l.text("Änderungen prüfen","Preview changes"),Action::Stage,"stage",false,true,desired,&mut focus_out);
                            button(r,l.text("Letzte Revision zurücknehmen","Roll back last revision"),Action::Rollback,"rollback",!model.rollback,false,desired,&mut focus_out);
                            button(r,l.text("Aktives Profil lokal exportieren","Export active profile locally"),Action::Export,"export",false,false,desired,&mut focus_out);
                        });
                    }
                });
            }
            if let Some(preview)=&model.preview{
                p.spawn(card()).with_children(|c|{
                    text(c,match preview.operation{Operation::Apply=>l.text("VORSCHAU · NOCH NICHT AKTIV","PREVIEW · NOT ACTIVE"),Operation::Rollback=>l.text("RÜCKNAHME · NOCH NICHT AKTIV","ROLLBACK · NOT ACTIVE")},TypeRole::Overline);
                    for change in &preview.changes{
                        text(c,format!("{}: {} → {}",change.key.label(l),exact(change.before,l),exact(change.after,l)),TypeRole::Metric);
                    }
                    text(c,l.text("Nur zukünftige Aktionen. Vergütetes Eis, Kontostand, bestehende Käufe und Feldabschlüsse bleiben erhalten.",
                        "Future actions only. Paid ice, wallet, existing purchases and completed fields stay intact."),TypeRole::Caption);
                    c.spawn(row()).with_children(|r|{
                        button(r,l.text("Am nächsten Host-Tick anwenden","Apply at next host tick"),Action::Confirm,"confirm",model.pending,true,desired,&mut focus_out);
                        button(r,l.text("Verwerfen","Discard"),Action::Discard,"discard",model.pending,false,desired,&mut focus_out);
                    });
                });
            } else if model.pending {
                p.spawn(card()).with_children(|c|text(c,l.text("Bestätigt · warte auf gemeinsamen Host-Tick. In Solo zum Spiel zurückkehren.","Confirmed · awaiting shared host tick. Resume play in solo."),TypeRole::Body));
            }
            if let Some(e)=&model.error{
                p.spawn(card()).with_children(|c|theme::label_color(c,e,TypeRole::Caption,RUST));
            }
            if let Some(s)=&model.status{p.spawn(card()).with_children(|c|text(c,s,TypeRole::Caption));}
            if !model.guest&&!model.journal.is_empty(){
                p.spawn(card()).with_children(|c|{
                    text(c,l.text("BESTÄTIGTE ÄNDERUNGEN","CONFIRMED CHANGES"),TypeRole::Overline);
                    for entry in &model.journal{
                        text(c,format!("{} {} · {} {} · {}",l.text("Revision","Revision"),entry.revision,l.text("Tick","Tick"),entry.tick,
                            match entry.operation{Operation::Apply=>l.text("Angewendet","Applied"),Operation::Rollback=>l.text("Zurückgenommen","Rolled back")}),TypeRole::Metric);
                        for d in &entry.changes{text(c,format!("{}: {} → {}",d.key.label(l),exact(d.before,l),exact(d.after,l)),TypeRole::Caption);}
                    }
                });
            }
        });
    }
    if let Some(mut f) = focus.take() {
        if let Some(candidate) = focus_out {
            f.set(candidate, FocusCause::Navigated);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e197_native_field_and_preview_use_actual_activate_without_guest_write() {
        let mut a = App::new();
        a.init_resource::<PanelModel>()
            .init_resource::<UiQueue>()
            .init_resource::<UiSignals>()
            .insert_resource(InputMode::Menu)
            .add_observer(activate);
        a.world_mut().spawn(PanelRoot);
        let v = EditableValue {
            key: LiveKey::Walk,
            value: 3.,
            min: 1.,
            max: 10.,
            unit: "m/s",
        };
        a.world_mut().resource_mut::<PanelModel>().confirmed = Some(ConfirmedView {
            revision: 0,
            effective_tick: 0,
            values: vec![v],
            profile_checksum: 1,
        });
        let field = a
            .world_mut()
            .spawn((Field(LiveKey::Walk), TextInput, EditableText::new("3,25")))
            .id();
        let step = a
            .world_mut()
            .spawn((Button, Action::Step(LiveKey::Walk, 1)))
            .id();
        let stage = a.world_mut().spawn((Button, Action::Stage)).id();
        a.world_mut().trigger(Activate { entity: step });
        let edited = a
            .world()
            .get::<EditableText>(field)
            .unwrap()
            .value()
            .to_string();
        assert!(parse(&edited).unwrap() > 3.25);
        a.world_mut().trigger(Activate { entity: stage });
        let ev = a
            .world_mut()
            .resource_mut::<UiQueue>()
            .0
            .pop_front()
            .unwrap();
        assert!(matches!(ev,Intent::Stage(values) if values[&LiveKey::Walk]==edited));
        a.world_mut().resource_mut::<PanelModel>().guest = true;
        a.world_mut().trigger(Activate { entity: step });
        a.world_mut().trigger(Activate { entity: stage });
        assert!(a.world().resource::<UiQueue>().0.is_empty());
        assert_eq!(
            a.world()
                .get::<EditableText>(field)
                .unwrap()
                .value()
                .to_string(),
            edited
        );
        for bad in ["NaN", "inf", "1,2.3", "", "1%", "1e999"] {
            assert!(parse(bad).is_err())
        }
        assert_eq!(parse("1,25").unwrap(), 1.25);
        assert_eq!(parse("1.25").unwrap(), 1.25);
    }
}
