use std::net::SocketAddr;
use std::sync::Once;

use calcite_brigadier::StringReader;
use calcite_data::packets::play::clientbound as play_out;
use calcite_items::ItemStack;
use calcite_protocol::play::{self, ActionRequest, ClickInput, ContainerClick, HashedItem, ItemAction};
use calcite_snbt::Problem;

use super::commands::run;
use super::join::Session;
use super::normalize::hex;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use super::waits::STEP;
use ClickInput::{Clone as Middle, Pickup, PickupAll, QuickCraft, QuickMove, Swap};

const INVENTORY: i32 = 0;
const OUTSIDE: i16 = -999;
const STALE: i32 = 100;
const WAND: &str = r#"{id:stick,count:3,components:{custom_name:"Wand",enchantments:{sharpness:2}}}"#;
const WAND_STACK: &str = r#"{id:stick,count:64,components:{custom_name:"Wand",enchantments:{sharpness:2}}}"#;
const SWORD: &str = "{id:diamond_sword,count:1,components:{damage:5}}";
const WRITTEN_BOOK: &str = r#"{id:written_book,count:1,components:{written_book_content:{pages:[{raw:"page"}],author:"Scribe",title:{raw:"Notes"},resolved:1b}}}"#;
const MODELLED_STICK: &str = r#"{id:stick,count:1,components:{custom_model_data:{strings:["tall","thin"]}}}"#;

const DIALOGS: &str = "minecraft:dialog";
const SHOWN_ITEM: &str = r#"{id:stick,count:1,components:{custom_name:{text:"Shown",hover_event:{action:"show_item",id:"minecraft:diamond_sword",count:2,components:{"minecraft:unbreakable":{},"minecraft:enchantment_glint_override":1b,"minecraft:custom_name":{text:"Inner",bold:1b}}}}}}"#;
const SHOWN_DIALOG: &str = r#"{id:stick,count:1,components:{custom_name:{text:"Talk",click_event:{action:"show_dialog",dialog:{type:"minecraft:notice",title:"Hello",pause:0b,after_action:"none"}},hover_event:{action:"show_entity",id:"minecraft:pig",uuid:[I;1,2,3,4],name:{text:"Piggy",italic:1b}}}}}"#;
const PREDICATED: &str = r#"{id:stick,count:1,components:{can_break:{blocks:"minecraft:stone",predicates:{"minecraft:damage":{durability:{min:2}},"minecraft:enchantments":[{enchantments:"minecraft:sharpness",levels:{min:1,max:3}}],"minecraft:written_book_content":{resolved:1b},"minecraft:unbreakable":{}}}}}"#;
const HASHED_SETUP: &[&str] = &[
    "clear @s",
    r#"item replace entity @s inventory.0 with stick[custom_name={text:"Shown",hover_event:{action:"show_item",id:"minecraft:diamond_sword",count:2,components:{"minecraft:unbreakable":{},"minecraft:enchantment_glint_override":true,"minecraft:custom_name":{text:"Inner",bold:true}}}}]"#,
    r#"item replace entity @s inventory.1 with stick[custom_name={text:"Talk",click_event:{action:"show_dialog",dialog:{type:"minecraft:notice",title:"Hello",pause:false,after_action:"none"}},hover_event:{action:"show_entity",id:"minecraft:pig",uuid:[I;1,2,3,4],name:{text:"Piggy",italic:true}}}]"#,
    r#"item replace entity @s inventory.2 with stick[can_break={blocks:"minecraft:stone",predicates:{"minecraft:damage":{durability:{min:2}},"minecraft:enchantments":[{enchantments:"minecraft:sharpness",levels:{min:1,max:3}}],"minecraft:written_book_content":{resolved:true},"minecraft:unbreakable":{}}}]"#,
];
const HASHED_CLICKS: &[Click] = &[
    click("pick up a name that shows an item", 9, 0, Pickup, &[(9, "")], SHOWN_ITEM),
    click("put the item name back", 9, 0, Pickup, &[(9, SHOWN_ITEM)], ""),
    click("pick up a name that shows a dialog and an entity", 10, 0, Pickup, &[(10, "")], SHOWN_DIALOG),
    click("put the dialog name back", 10, 0, Pickup, &[(10, SHOWN_DIALOG)], ""),
    click("pick up a stick with component predicates", 11, 0, Pickup, &[(11, "")], PREDICATED),
    click("put the predicates back", 11, 0, Pickup, &[(11, PREDICATED)], ""),
];

pub struct Click {
    label: &'static str,
    slot: i16,
    button: i8,
    input: ClickInput,
    changed: &'static [(i16, &'static str)],
    carried: &'static str,
}

pub const fn click(
    label: &'static str,
    slot: i16,
    button: i8,
    input: ClickInput,
    changed: &'static [(i16, &'static str)],
    carried: &'static str,
) -> Click {
    Click {
        label,
        slot,
        button,
        input,
        changed,
        carried,
    }
}

const DRAGGED_PAST_THE_START: &[Click] = &[
    click("pick up the apples", 44, 0, Pickup, &[(44, "")], "apple 3"),
    click("start a drag", OUTSIDE, 0, QuickCraft, &[], "apple 3"),
    click("drag over a negative slot", -5, 1, QuickCraft, &[], "apple 3"),
];

const SETUP: &[&str] = &[
    "clear",
    "item replace entity @s hotbar.0 with stone 10",
    "item replace entity @s hotbar.1 with stone 60",
    "item replace entity @s hotbar.2 with stick 5",
    "item replace entity @s inventory.0 with diamond_sword[damage=5]",
    "item replace entity @s inventory.1 with iron_helmet",
    r#"item replace entity @s inventory.2 with stick[custom_name="Wand",enchantments={sharpness:2}] 3"#,
    "item replace entity @s inventory.3 with shield",
];

const SURVIVAL_CLICKS: &[Click] = &[
    click("pick up stone", 36, 0, Pickup, &[(36, "")], "stone 10"),
    click("place stone", 40, 0, Pickup, &[(40, "stone 10")], ""),
    click("take half", 40, 1, Pickup, &[(40, "stone 5")], "stone 5"),
    click("place one", 41, 1, Pickup, &[(41, "stone 1")], "stone 4"),
    click("merge into stack", 37, 0, Pickup, &[(37, "stone 64")], ""),
    click("shift from hotbar", 37, 0, QuickMove, &[(37, ""), (13, "stone 64")], ""),
    click("shift helmet", 10, 0, QuickMove, &[(10, ""), (5, "iron_helmet 1")], ""),
    click("shift shield unpredicted", 12, 0, QuickMove, &[], ""),
    click("swap into empty hotbar", 9, 0, Swap, &[(9, ""), (36, SWORD)], ""),
    click("swap with offhand", 13, 40, Swap, &[(13, "shield 1"), (45, "stone 64")], ""),
    click("swap occupied", 11, 2, Swap, &[(11, "stick 5"), (38, WAND)], ""),
    click("pick up named", 38, 0, Pickup, &[(38, "")], WAND),
    click("wrong armor prediction", 6, 0, Pickup, &[(6, WAND)], ""),
    click("return named", 38, 0, Pickup, &[(38, WAND)], ""),
    click("clone in survival", 13, 2, Middle, &[], ""),
    click("drop outside empty", OUTSIDE, 0, Pickup, &[], ""),
    click("unknown button", 13, 5, Pickup, &[], ""),
    click("slot too high", 100, 0, Pickup, &[(13, "")], "shield 1"),
    click("negative slot", -1, 0, Pickup, &[], ""),
];

const STALE_CLICK: Click = click("stale state", 40, 0, Pickup, &[(40, "")], "stone 5");

const DRAG_CLICKS: &[Click] = &[
    click("drag start", OUTSIDE, 0, QuickCraft, &[], "stone 5"),
    click("drag first", 14, 1, QuickCraft, &[], "stone 5"),
    click("drag second", 15, 1, QuickCraft, &[], "stone 5"),
    click("drag again", 15, 1, QuickCraft, &[], "stone 5"),
    click("drag third", 16, 1, QuickCraft, &[], "stone 5"),
    click("drag end", OUTSIDE, 2, QuickCraft, &[(14, "stone 1"), (15, "stone 1"), (16, "stone 1")], "stone 2"),
    click("right drag start", OUTSIDE, 4, QuickCraft, &[], "stone 2"),
    click("right drag first", 17, 5, QuickCraft, &[], "stone 2"),
    click("right drag second", 18, 5, QuickCraft, &[], "stone 2"),
    click("right drag end", OUTSIDE, 6, QuickCraft, &[(17, "stone 1"), (18, "stone 1")], ""),
    click("drag without start", 19, 1, QuickCraft, &[], ""),
    click("pick up single", 41, 0, Pickup, &[(41, "")], "stone 1"),
    click("single drag start", OUTSIDE, 0, QuickCraft, &[], "stone 1"),
    click("single drag slot", 19, 1, QuickCraft, &[], "stone 1"),
    click("single drag end", OUTSIDE, 2, QuickCraft, &[(19, "stone 1")], ""),
    click("drag interrupted start", OUTSIDE, 0, QuickCraft, &[], ""),
    click("pick up for gathering", 14, 0, Pickup, &[(14, "")], "stone 1"),
    click(
        "gather all",
        14,
        0,
        PickupAll,
        &[(15, ""), (16, ""), (17, ""), (18, ""), (19, ""), (45, "stone 6")],
        "stone 64",
    ),
    click("place gathered", 20, 0, Pickup, &[(20, "stone 64")], ""),
    click("gather backwards unpredicted", 20, 1, PickupAll, &[], ""),
];

const CREATIVE_CLICKS: &[Click] = &[
    click("clone named", 38, 2, Middle, &[], WAND_STACK),
    click("place clone", 21, 0, Pickup, &[(21, WAND_STACK)], ""),
    click("pick up sticks", 11, 0, Pickup, &[(11, "")], "stick 5"),
    click("clone drag start", OUTSIDE, 8, QuickCraft, &[], "stick 5"),
    click("clone drag first", 22, 9, QuickCraft, &[], "stick 5"),
    click("clone drag second", 23, 9, QuickCraft, &[], "stick 5"),
    click("clone drag end", OUTSIDE, 10, QuickCraft, &[(22, "stick 64"), (23, "stick 64")], ""),
];

const ARMOR_CLICKS: &[Click] = &[
    click("pick up cursed", 6, 0, Pickup, &[(6, "")], "iron_chestplate 1"),
    click("shift cursed", 6, 0, QuickMove, &[], ""),
    click("pick up golden helmet", 19, 0, Pickup, &[(19, "")], "golden_helmet 1"),
    click("swap helmets", 5, 0, Pickup, &[(5, "golden_helmet 1")], "iron_helmet 1"),
    click("helmet onto leggings", 7, 0, Pickup, &[], "iron_helmet 1"),
    click("helmet onto chest", 6, 1, Pickup, &[], "iron_helmet 1"),
    click("put helmet back", 19, 0, Pickup, &[(19, "iron_helmet 1")], ""),
    click("pick up dirt", 24, 0, Pickup, &[(24, "")], "dirt 7"),
    click("dirt into grid", 1, 1, Pickup, &[(1, "dirt 1")], "dirt 6"),
    click("dirt into result", 0, 0, Pickup, &[], "dirt 6"),
];

fn stack(text: &str) -> Option<ItemStack> {
    if text.is_empty() {
        return None;
    }
    let snbt = match text.split_once(' ') {
        Some((item, count)) if !text.starts_with('{') => format!("{{id:{item},count:{count}}}"),
        _ => text.to_owned(),
    };
    let tag = calcite_snbt::parse::<Problem>(&mut StringReader::new(&snbt)).expect("test stacks are SNBT");
    Some(ItemStack::decode(&tag).expect("test stacks decode"))
}

fn hashed(text: &str) -> Option<HashedItem> {
    static DIALOG_HASHES: Once = Once::new();
    DIALOG_HASHES.call_once(|| {
        calcite_parity::install_reference();
        calcite_registries::install_vanilla();
        calcite_items::hashing::install_dialog_hasher(|dialog| calcite_registries::hash_inline(DIALOGS, dialog));
    });
    stack(text).map(|stack| stack.hashed())
}

fn accepted_clicks(session: &mut Session, predicted: &[Click]) {
    let corrections = [play_out::CONTAINER_SET_SLOT, play_out::CONTAINER_SET_CONTENT, play_out::SET_CURSOR_ITEM].map(|id| hex(&[id as u8]));
    for click in predicted {
        let before = session.transcript.packets.len();
        clicks(session, std::slice::from_ref(click));
        let corrected = session.transcript.packets[before..].iter().any(|entry| corrections.iter().any(|id| entry.starts_with(id)));
        assert!(!corrected, "{}: the server corrected a stack hashed the way HashOps hashes it", click.label);
    }
}

fn send_click(session: &mut Session, click: &Click, state_id: i32, container: i32) {
    let packet = play::container_click(&ContainerClick {
        container,
        state_id,
        slot: click.slot,
        button: click.button,
        input: click.input,
        changed: click.changed.iter().map(|(slot, text)| (*slot, hashed(text))).collect(),
        carried: hashed(click.carried),
    });
    session.step(click.label, &[packet], STEP);
}

pub fn clicks(session: &mut Session, clicks: &[Click]) {
    for click in clicks {
        let state = session.transcript.state_id;
        send_click(session, click, state, INVENTORY);
    }
}

pub fn container_clicks(session: &mut Session, clicks: &[Click]) {
    for click in clicks {
        let (state, container) = (session.transcript.state_id, session.transcript.container);
        send_click(session, click, state, container);
    }
}

pub fn creative_slot(session: &mut Session, label: &str, slot: i16, text: &str) {
    let mut item = Vec::new();
    ItemStack::write_untrusted(stack(text).as_ref(), &mut item);
    session.step(label, &[play::set_creative_mode_slot(slot, &item)], STEP);
}

fn swap_hands(session: &mut Session) {
    let request = ActionRequest {
        action: ItemAction::SwapItemWithOffhand,
        position: 0,
        direction: 0,
        sequence: 0,
    };
    session.step("swap hands", &[play::player_action(&request)], STEP);
}

fn clicking(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    run(session, SETUP);
    clicks(session, SURVIVAL_CLICKS);
    let state = session.transcript.state_id;
    send_click(session, &click("other container", 13, 0, Pickup, &[], ""), state, 1);
    send_click(session, &STALE_CLICK, state + STALE, INVENTORY);
    clicks(session, DRAG_CLICKS);
    run(session, &["gamemode creative"]);
    clicks(session, CREATIVE_CLICKS);
    creative_slot(session, "creative stone", 24, "stone 7");
    creative_slot(session, "creative leggings", 7, "diamond_leggings 1");
    creative_slot(session, "creative named", 25, WAND);
    creative_slot(session, "creative empty", 25, "");
    creative_slot(session, "creative result slot", 0, "stone 1");
    creative_slot(session, "creative past the end", 46, "stone 1");
    creative_slot(session, "creative overstacked", 26, "diamond_sword 2");
    creative_slot(session, "creative written book", 27, WRITTEN_BOOK);
    creative_slot(session, "creative modelled stick", 28, MODELLED_STICK);
    swap_hands(session);
    run(session, &["gamemode spectator"]);
    clicks(session, &[click("spectator click", 24, 0, Pickup, &[(24, "")], "stone 7")]);
    run(session, &[
        "gamemode survival",
        "item replace entity @s armor.chest with iron_chestplate[enchantments={binding_curse:1}]",
        "item replace entity @s inventory.10 with golden_helmet",
        "item replace entity @s inventory.15 with dirt 7",
    ]);
    clicks(session, ARMOR_CLICKS);
    clicks(session, &[click("dirt into second slot", 2, 1, Pickup, &[(2, "dirt 1")], "dirt 5")]);
    run(session, &["clear @s dirt 2", "clear @s dirt 0"]);
    clicks(session, &[click("dirt into third slot", 3, 1, Pickup, &[(3, "dirt 1")], "dirt 3")]);
    clicks(session, &[click("put the dirt back", 3, 0, Pickup, &[(3, "dirt 4")], "")]);
    session.step("close inventory", &[play::container_close(INVENTORY)], STEP);
    swap_hands(session);
    run(session, HASHED_SETUP);
    accepted_clicks(session, HASHED_CLICKS);
    clicks(session, &[click("swap with a negative slot, whose crash disconnects", -5, 0, Swap, &[], "")]);
}

fn negative_drag(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    run(session, &["item replace entity @s hotbar.8 with apple 3"]);
    clicks(session, DRAGGED_PAST_THE_START);
}

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), "inventory clicks", &[(OPERATOR, clicking), (OPERATOR, negative_drag)])
}
