//! The item slot's layout, child, state and attribute ids, and its icon recipes.

use super::*;

/// The layout enum `0x10000038` (DAT type `0x23`) resolves to the shipped `ItemSlot` layout
/// `0x21000037`, which is never named here: a screen
/// names an enum and the installed resolver answers it.
pub const ITEM_SLOT_LAYOUT: LayoutEnum = LayoutEnum(0x1000_0038);

/// The two `UiItemWidget` states, from `ItemListWidget`'s own call sites.
pub mod item_state {
    use dereth_ui::StateId;
    /// Slot state `0x1000001C` — the empty slot. The item-list flush, the empty-slot insert
    /// and slot creation all end here, and a slot state of `0x1000001C` is the client's own
    /// test for "this slot is free".
    pub const EMPTY: StateId = StateId(0x1000_001C);
    /// Slot state `0x1000001D` — the slot holds an object.
    pub const OCCUPIED: StateId = StateId(0x1000_001D);
}

/// The four states the item list writes onto
/// the slot's drop-hint element, and the *whole* of what the retail client shows while an item is
/// being dragged.
///
/// # It is not a cursor
///
/// The green arrows, circles and red crosses shown while moving an item (for instance into a
/// pack) are **not a mouse cursor**:
///
/// * The client's cursor state
///   machine, transcribed in `dereth_desktop::cursor`, has **no drag arm**. Its nine
///   branches are busy / target-mode / combat-mode only, and none of them reads the drag state.
/// * The per-element override has exactly **one** caller in the
///   whole retail client (an animated-cursor media track).
///   Nothing on any drag path sets a cursor.
/// * The shipped `UICURSOR` mapper's 41 names, read out of `client_portal.dat`, contain no drag
///   cursor at all: 1..15 are the `Default`/`Combat`/`Spellcast`/`Examine`/`Use`/`Wait` pairs,
///   16..38 are the `Move_*` family (`Move_Forward_Run` … `Move_StandStill`) and 39..41 are the
///   `TargetedUse` triple.
///
/// The hint is a **child element of the slot under the pointer**, put into one of these states.
/// The element manager's mouse-over switch is the only producer of element message `0x3E`
/// in the client (`p1 = 0` leaving and `p1 = 1` entering), and
/// the UI item element's element-message handler turns its `0x3E` arm into
/// the item list's drag-over, which chooses one of the three live states
/// below. See [`ItemListWidget::drag_over`].
pub mod drag_accept_state {
    use dereth_ui::StateId;
    /// `0x1000003F` — **no hint**. The slot's element-message handler, on `p1 == 0` (leave),
    /// resets the drop hint to this when its state is anything else, and its `0x15` arm sets
    /// this state on the slot the drop landed on.
    pub const NONE: StateId = StateId(0x1000_003F);
    /// `0x10000040` — **this slot will take the drop.**.
    pub const ACCEPT: StateId = StateId(0x1000_0040);
    /// `0x10000041` — **this slot will refuse it.**.
    pub const REFUSE: StateId = StateId(0x1000_0041);
    /// `0x10000046` — **into this container.**, reached only on a
    /// container list, over a non-empty slot holding a pack with a free slot in it.
    pub const INTO_CONTAINER: StateId = StateId(0x1000_0046);
}

/// The item-slot child ids bound during initialization, in call order.
///
/// The range is `0x1000033B`…`0x10000558` and the count 23; these are the ids slot
/// initialisation actually names. `0x10000349` is fetched **twice** — the retail client assigns the
/// ghost element at the fourth lookup and again at the tenth — which is why the list has 22
/// distinct entries plus the drag icon `0x10000345` that slot initialisation *creates* rather
/// than finds.
pub mod child {
    /// The base icon. Setting the slot's state sets **this** element's state, so it is
    /// the one element an item slot cannot do without.
    pub const ICON: u32 = 0x1000_033B;
    /// The overlay container.
    pub const OVERLAYS: u32 = 0x1000_033C;
    /// The selection ring.
    pub const SELECTED: u32 = 0x1000_0342;
    /// The ghost — what the waiting state (an outstanding move) shows.
    pub const GHOSTED: u32 = 0x1000_0349;
    /// The shortcut numeral.
    pub const SHORTCUT_NUM: u32 = 0x1000_034A;
    /// The sell marker.
    pub const SELL_STATE: u32 = 0x1000_0437;
    /// The trade marker.
    pub const TRADE_STATE: u32 = 0x1000_0438;
    /// The open-container frame.
    pub const OPEN_CONTAINER: u32 = 0x1000_0450;
    /// The drop hint.
    pub const DRAG_ACCEPT: u32 = 0x1000_045A;
    /// The capacity bar — a `Meter`, filled through attribute `0x69`.
    pub const CAPACITY_BAR: u32 = 0x1000_0347;
    /// The structure bar — ditto.
    pub const STRUCTURE_BAR: u32 = 0x1000_0348;
    /// The text — the spell name on a spell shortcut.
    pub const TEXT: u32 = 0x1000_0344;
    /// The stack count.
    pub const QUANTITY: u32 = 0x1000_04F5;
    /// The drag icon, which slot initialisation **creates** from the same `ItemSlot` layout
    /// rather than finding, and then hides.
    pub const DRAG_ICON: u32 = 0x1000_0345;
    /// The ten cooldown wedges (10 %…100 %), in the order the slot binds them and in the
    /// order the cooldown display tests them.
    ///
    /// The ten are one **wedge each**, not ten layers of a pie: the shipped images are
    /// `0x060067CF`…`0x060067D8`, each a full 32×32 overlay, and the display function shows
    /// **exactly one** of them (see `ItemSlot::update_cooldown_display`).
    ///
    pub const COOLDOWN: [u32; 10] = [
        0x1000_054F,
        0x1000_0550,
        0x1000_0551,
        0x1000_0552,
        0x1000_0553,
        0x1000_0554,
        0x1000_0555,
        0x1000_0556,
        0x1000_0557,
        0x1000_0558,
    ];
}

/// The tables a slot's picture is composited out of, and their rows
/// ([`dereth_presentation::icon::rows`]).
///
/// A region carries one `GraphicRef`, so a slot's picture is no stack of elements: all of an icon's
/// pictures are made into one ([`dereth_ui::region::composite`]), which is the slot's icon element's,
/// and the slot's root carries none, which is what the shipped layout says it carries.
pub mod icon_background {
    pub use dereth_presentation::icon::rows::*;

    /// [`effect_surface_by`] of the interface's own files.
    #[must_use]
    pub fn effect_surface(
        ui: &dereth_ui::UiSystem,
        effects: u32,
    ) -> Option<dereth_primitives::DataId> {
        effect_surface_by(
            &|g, v| ui.env().cloned().and_then(|e| e.did_by_enum(g, v)),
            effects,
        )
    }
}

/// The recipe of a thing's icon, by any enum lookup `(group, value)`: the game data's own for an
/// interface without a UI system. And a spell's.
pub use dereth_presentation::icon::{object as object_recipe_by, spell as spell_recipe_by};

/// The icon of the thing in a slot, as a recipe.
///
/// Every enum lookup goes through [`crate::env::did_by_enum`], which memoises, so a grid of 102
/// cells costs at most two mapper reads for the whole pass however many cells share a type.
#[must_use]
pub fn object_recipe(
    ui: &UiSystem,
    d: &crate::view::SlotDecoration,
) -> dereth_ui::region::IconRecipe {
    object_recipe_by(
        &|g, v| ui.env().cloned().and_then(|e| e.did_by_enum(g, v)),
        d,
    )
}

/// The picture an icon element draws for `recipe`; `None` when it resolves no base.
pub(crate) fn icon_graphic(recipe: dereth_ui::region::IconRecipe) -> Option<dereth_ui::GraphicRef> {
    Some(dereth_ui::GraphicRef {
        did: recipe.base()?,
        source: dereth_ui::ImageSource::World,
        width: 0,
        height: 0,
        opaque: None,
        op: Some(dereth_ui::region::SurfaceOp::Icon(recipe)),
    })
}

/// The icon of a spell, as a recipe.
///
/// `power` is the first component's power, which reaches this crate as
/// [`crate::view::SpellEntry::icon_power`]; `bitfield` is the spell's bitfield.
#[must_use]
pub fn spell_recipe(
    ui: &UiSystem,
    power: u32,
    icon: Option<DataId>,
    bitfield: u32,
) -> dereth_ui::region::IconRecipe {
    spell_recipe_by(
        &|g, v| ui.env().cloned().and_then(|e| e.did_by_enum(g, v)),
        power,
        icon,
        bitfield,
    )
}

/// The item-list attributes read here, with their retail `MasterProperty` names.
pub mod attr {
    /// `UI_ItemList_ItemSlotID` — **the element id of the `ItemSlot` root this list's slots are
    /// built from**, per list. Bank 1 of the quickbar names `0x1000043B`…`0x10000443` and bank 2
    /// `0x100006C1`…`0x100006C9`; the default is `0x1000033A`.
    pub const ITEM_SLOT_ID: u32 = 0x1000_000E;
    /// `UI_ItemList_IsContainer` — this list shows side packs, not loose items.
    pub const IS_CONTAINER: u32 = 0x1000_0011;
    /// `UI_ItemList_IsShortcut`.
    pub const IS_SHORTCUT: u32 = 0x1000_0012;
    /// `UI_ItemList_IsVendor`.
    pub const IS_VENDOR: u32 = 0x1000_0013;
    /// `UI_ItemList_IsSalvage`.
    pub const IS_SALVAGE: u32 = 0x1000_0014;
    /// `UI_ItemList_FixedListSize` — `-1` means "grow to fill", anything else is a slot count.
    /// Written from the container's items capacity or containers capacity.
    pub const FIXED_LIST_SIZE: u32 = 0x1000_0015;
    /// `UI_ItemList_AllowDragging`.
    pub const ALLOW_DRAGGING: u32 = 0x1000_0016;
    /// `UI_ItemList_AtLeastOneEmptySlot`.
    pub const AT_LEAST_ONE_EMPTY: u32 = 0x1000_0017;
    /// `UI_ItemList_SingleSelection` — the list's single-selection flag, read by
    /// the item-list initialisation and by nothing else.
    ///
    /// It gates all three arms of the duplicate-slot rule:
    /// `ItemListWidget::handle_single_selection`, the "selectable unless already in the list" a
    /// new slot gets, and the re-enable when the list deletes an item.
    ///
    /// **It is true on exactly one shipped list.** A calibrated scan of all 101 layouts finds
    /// `0x10000052` declared on two elements — `0x100000C5` in `classic_vendor` (`0x21000012`)
    /// and `0x10000339` in the shared base layout `0x2100003D`, whose value is the template's
    /// `false` — and reading the *resolved* attribute off the live gameplay tree (which is what
    /// inheritance through `base_element`/`base_layout` makes different from the raw scan) gives
    /// **1 of 65** item lists `true`: the vendor's. So the backpack grid, both container strips,
    /// the paper doll, the spellbook and all eighteen quickbar tiles take the `false` arm, and a
    /// duplicated id in any of them keeps two rings **in retail too**.
    pub const SINGLE_SELECTION: u32 = 0x1000_0052;
    /// `UICore_ListBox_horizontal` — bit 0 of the list box's flags.
    pub const HORIZONTAL: u32 = 0x5C;
    /// `UICore_ListBox_max_columns`.
    ///
    /// The retail `MasterProperty` names are `UICore_ListBox_max_columns` (`0x5F`) and
    /// `UICore_ListBox_max_rows` (`0x60`) — not "rows/cols" — and the list-box layout pass reads
    /// **only** `0x5F`, straight into the column count.
    pub const MAX_COLUMNS: u32 = 0x5F;
    /// `UICore_ListBox_max_rows`. Read by nothing in `ListBox`; carried for completeness.
    pub const MAX_ROWS: u32 = 0x60;

    /// `UI_ItemList_ShortcutOverlayArray` — the **eighteen numerals**
    /// indexes by slot number when the slot holds something and is not ghosted.
    ///
    /// Despite the `UI_ItemList_` prefix the property is carried by
    /// [`child::SHORTCUT_NUM`](super::super::child::SHORTCUT_NUM) — the shortcut numeral, the element the
    /// shortcut-number write reads it off and sets the image of — and by nothing else in the
    /// shipped gameplay tree. In `0x21000005` the first nine entries are the distinct
    /// numerals `0x0600109E`…`0x060010A6` and entries 9…17 are nine copies of `0x060074D3`, which
    /// is why bank 2 has no numbers of its own.
    pub const SHORTCUT_OVERLAY_ARRAY: u32 = 0x1000_0042;
    /// `UI_ItemList_ShortcutOverlayArray_Ghosted` — the same eighteen in the greyed form
    /// (`0x06001ACC`…`0x06001AD4`, then `0x060074D2`), used while the toolbar is inactive.
    pub const SHORTCUT_OVERLAY_ARRAY_GHOSTED: u32 = 0x1000_0043;
    /// `UI_ItemList_ShortcutOverlayArray_Empty` — the array the shortcut-number write picks when
    /// the icon is in state `0x1000001C`.
    ///
    /// **No element in the shipped `0x21000005` tree carries it**, so the empty arm of
    /// the shortcut-number write finds no array and — because both the image write and the show
    /// happen only when the array lookup succeeds — does nothing at all.
    /// An empty quickbar tile therefore gets its number from somewhere else entirely — its own
    /// `ItemSlot` root's `0x1000001C` frame; see
    /// [`ShortcutBar`](crate::toolbar::shortcuts::ShortcutBar).
    pub const SHORTCUT_OVERLAY_ARRAY_EMPTY: u32 = 0x1000_005E;
    /// `UI_ItemList_ShortcutOverlay` — the member id every entry of those three arrays carries.
    pub const SHORTCUT_OVERLAY: u32 = 0x1000_0044;
}

/// The five properties written onto the drag icon and read back from that proxy.
///
/// They are the drag's whole payload: after the source instance properties are copied onto the
/// proxy, that proxy alone says which object (or spell) is in
/// flight and which kind of list it left, and uses nothing else.
/// The drop-item flags — the enum [`inq_drop_icon_info`] packs its four booleans into
/// (`NONE 0`, `IS_CONTAINER 1`, `IS_VENDOR 2`, `IS_SHORTCUT 4`,
/// `IS_SALVAGE 8`).
///
/// Pinned as literals here, and not only used through [`DropIconInfo::flags`]'s shifts, because a
/// test that reads a constant through the same symbol it wrote it through cannot detect a wrong
/// constant.
pub mod drag_flags {
    /// The container bit — the dragged **object** is a container, taken off the drag proxy's
    /// `0x10000011`, written from the source slot's container flag.
    pub const IS_CONTAINER: u32 = 1;
    /// The vendor bit.
    pub const IS_VENDOR: u32 = 2;
    /// The shortcut bit.
    pub const IS_SHORTCUT: u32 = 4;
    /// The salvage bit.
    pub const IS_SALVAGE: u32 = 8;
    /// The client's `flags & 0xE` — vendor, shortcut or salvage.
    pub const NOT_AN_INVENTORY_MOVE: u32 = IS_VENDOR | IS_SHORTCUT | IS_SALVAGE;
}

pub mod drag_attr {
    /// The dragged object's id.
    pub const ITEM_ID: u32 = 0x1000_000F;
    /// The dragged spell's id, when the slot held a spell rather than an object.
    pub const SPELL_ID: u32 = 0x1000_0010;
    /// Drop-item flag bit 0 — the slot's object is itself a container.
    pub const IS_CONTAINER: u32 = 0x1000_0011;
    /// The source list was a shortcut bar.
    pub const IS_SHORTCUT: u32 = 0x1000_0012;
    /// The source list was a vendor's.
    pub const IS_VENDOR: u32 = 0x1000_0013;
    /// The source list was the salvage window's.
    pub const IS_SALVAGE: u32 = 0x1000_0014;
}

/// `SetAttribute_* ` for a value type [`UiSystem`] has no typed setter for:
/// write into the element's `instance_properties`, then `on_set_attribute`.
/// `pub(crate)` because another screen writes the
/// same `0x1000000F`/`0x10000011` pair onto its own drag icon, and a second copy of a
/// three-line attribute writer is worse than a visibility change.
pub(crate) fn set_attr(ui: &mut UiSystem, h: ElemHandle, id: u32, v: PropertyValue) {
    if let Some(n) = ui.node_mut(h) {
        n.instance_properties.set(id, v.clone());
    }
    ui.on_set_attribute(h, id, Some(&v));
}
