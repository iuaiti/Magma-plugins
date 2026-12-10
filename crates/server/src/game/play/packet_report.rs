use std::borrow::Cow;

use calcite_java::{double_to_string, float_to_string};
use calcite_protocol::play::{InteractRequest, Serverbound, UseItemRequest};

use super::menu::describe_click;
use super::swing::OFF_HAND;
use crate::log;

const HANDS: [&str; 2] = ["MAIN_HAND", "OFF_HAND"];
const HIT_RESULT: &str = "net.minecraft.world.phys.BlockHitResult@0";
pub const ACTION_PACKET: &str = "net.minecraft.network.protocol.game.ServerboundPlayerActionPacket@0";

pub fn suppress_error(packet: &str, exception: &str) {
    log::error(&format!("Failed to handle packet {packet}, suppressing error
{exception}"));
}

impl super::PlayListener {
    pub(in crate::game) fn fail_packet(&mut self, packet: &str, exception: &str) {
        suppress_error(packet, exception);
        self.packet_failed = true;
    }

    pub fn take_packet_failure(&mut self) -> bool {
        std::mem::take(&mut self.packet_failed)
    }
}

pub fn hand_name(hand: i32) -> &'static str {
    HANDS[usize::from(hand == OFF_HAND)]
}

pub fn use_item_on(hand: i32, sequence: i32) -> String {
    format!("ServerboundUseItemOnPacket[hand={}, hitResult={HIT_RESULT}, sequence={sequence}]", hand_name(hand))
}

pub fn use_item(request: &UseItemRequest) -> String {
    let (hand, yaw, pitch) = (hand_name(request.hand), float_to_string(request.yaw), float_to_string(request.pitch));
    format!("ServerboundUseItemPacket[hand={hand}, sequence={}, yRot={yaw}, xRot={pitch}]", request.sequence)
}

fn interact(request: &InteractRequest) -> String {
    let [x, y, z] = request.location.map(double_to_string);
    format!(
        "ServerboundInteractPacket[entityId={}, hand={}, location=({x}, {y}, {z}), usingSecondaryAction={}]",
        request.entity,
        hand_name(request.hand),
        request.secondary
    )
}

pub fn describe(packet: &Serverbound) -> Cow<'static, str> {
    Cow::Owned(match packet {
        Serverbound::UseItemOn(request) => use_item_on(request.hand, request.sequence),
        Serverbound::UseItem(request) => use_item(request),
        Serverbound::Attack(entity) => format!("ServerboundAttackPacket[entityId={entity}]"),
        Serverbound::Interact(request) => interact(request),
        Serverbound::ContainerClick(click) => describe_click(click),
        Serverbound::ContainerButtonClick { container, button } => format!("ServerboundContainerButtonClickPacket[containerId={container}, buttonId={button}]"),
        Serverbound::PickItemFromBlock { pos: [x, y, z], include_data } => format!("ServerboundPickItemFromBlockPacket[pos=BlockPos{{x={x}, y={y}, z={z}}}, includeData={include_data}]"),
        Serverbound::PickItemFromEntity { id, include_data } => format!("ServerboundPickItemFromEntityPacket[id={id}, includeData={include_data}]"),
        Serverbound::ChunkBatchReceived(rate) => format!("ServerboundChunkBatchReceivedPacket[desiredChunksPerTick={}]", float_to_string(*rate)),
        Serverbound::ClientTickEnd => return Cow::Borrowed("ServerboundClientTickEndPacket[]"),
        Serverbound::PlayerLoaded => return Cow::Borrowed("ServerboundPlayerLoadedPacket[]"),
        Serverbound::Punch => return Cow::Borrowed("ServerboundPunchPacket[]"),
        other => return Cow::Borrowed(identity(other)),
    })
}

fn identity(packet: &Serverbound) -> &'static str {
    match packet {
        Serverbound::MovePlayer(movement) => match (movement.position.is_some(), movement.rotation.is_some()) {
            (true, true) => "net.minecraft.network.protocol.game.ServerboundMovePlayerPacket$PosRot@0",
            (true, false) => "net.minecraft.network.protocol.game.ServerboundMovePlayerPacket$Pos@0",
            (false, true) => "net.minecraft.network.protocol.game.ServerboundMovePlayerPacket$Rot@0",
            (false, false) => "net.minecraft.network.protocol.game.ServerboundMovePlayerPacket$StatusOnly@0",
        },
        Serverbound::Action(_) => ACTION_PACKET,
        Serverbound::PlayerCommand(..) => "net.minecraft.network.protocol.game.ServerboundPlayerCommandPacket@0",
        Serverbound::SetCarriedItem(_) => "net.minecraft.network.protocol.game.ServerboundSetCarriedItemPacket@0",
        Serverbound::PlayerAbilities { .. } => "net.minecraft.network.protocol.game.ServerboundPlayerAbilitiesPacket@0",
        Serverbound::PaddleBoat { .. } => "net.minecraft.network.protocol.game.ServerboundPaddleBoatPacket@0",
        Serverbound::TeleportToEntity(_) => "net.minecraft.network.protocol.game.ServerboundTeleportToEntityPacket@0",
        Serverbound::ClientCommand(_) => "net.minecraft.network.protocol.game.ServerboundClientCommandPacket@0",
        Serverbound::ContainerClose(_) => "net.minecraft.network.protocol.game.ServerboundContainerClosePacket@0",
        Serverbound::RenameItem(_) => "net.minecraft.network.protocol.game.ServerboundRenameItemPacket@0",
        Serverbound::SelectTrade(_) => "net.minecraft.network.protocol.game.ServerboundSelectTradePacket@0",
        Serverbound::SetCommandBlock(_) => "net.minecraft.network.protocol.game.ServerboundSetCommandBlockPacket@0",
        Serverbound::SetCommandMinecart { .. } => "net.minecraft.network.protocol.game.ServerboundSetCommandMinecartPacket@0",
        Serverbound::SetStructureBlock(_) => "net.minecraft.network.protocol.game.ServerboundSetStructureBlockPacket@0",
        Serverbound::SetJigsawBlock(_) => "net.minecraft.network.protocol.game.ServerboundSetJigsawBlockPacket@0",
        Serverbound::JigsawGenerate(_) => "net.minecraft.network.protocol.game.ServerboundJigsawGeneratePacket@0",
        Serverbound::LockDifficulty(_) => "net.minecraft.network.protocol.game.ServerboundLockDifficultyPacket@0",
        Serverbound::RecipeBookSettings { .. } => "net.minecraft.network.protocol.game.ServerboundRecipeBookChangeSettingsPacket@0",
        Serverbound::SeenAdvancements(_) => "net.minecraft.network.protocol.game.ServerboundSeenAdvancementsPacket@0",
        Serverbound::BlockEntityTagQuery { .. } => "net.minecraft.network.protocol.game.ServerboundBlockEntityTagQueryPacket@0",
        Serverbound::EntityTagQuery { .. } => "net.minecraft.network.protocol.game.ServerboundEntityTagQueryPacket@0",
        Serverbound::ConfigurationAcknowledged => "net.minecraft.network.protocol.game.ServerboundConfigurationAcknowledgedPacket@0",
        _ => "net.minecraft.network.protocol.Packet@0",
    }
}
