#![forbid(unsafe_code)]
#![deny(clippy::all)]
//! Frozen java-packets v0.1 clientbound Play bridge (138 variants, 137 wire IDs).
//! Components, number formats and inline dialogs are lossless SNBT (JSON text
//! components are accepted as SNBT-compatible JSON). Items are native ItemStack
//! SNBT {id,count,components}; {} is empty. Velocity strings are JSON [x,y,z].
//! Opaque structured strings use wire:<hex> only at precisely parsed boundaries
//! (advancement definitions and recipe displays); links/progress use JSON.
//! Missing 26.4 fields get documented defaults in v26_4; decode returns Unknown
//! rather than discard any non-default data. CWorldEvent aliases CLevelEvent.

mod structured;
#[cfg(test)]
mod tests;
mod v26_4;
mod wire;

use crate::plugin::bindings::generated::pumpkin::plugin::java_packets as wit;
use calcite_data::packets::play::clientbound as ids;
use calcite_protocol::PacketWriter;
use wire::*;
use wit::ClientboundPacket as P;

pub(crate) fn encode(packet: &P) -> Result<Vec<u8>> {
    let bytes = encode_inner(packet)?;
    ensure(
        bytes.len() <= calcite_protocol::MAX_FRAME_BODY,
        "clientbound packet too large",
    )?;
    Ok(bytes)
}

pub(crate) fn decode(packet_id: i32, payload: &[u8]) -> P {
    // No caller may observe a partial record. Native parsers are never allowed
    // to panic across the plugin/network trust boundary.
    std::panic::catch_unwind(|| {
        let mut reader = R::new(payload);
        let packet = decode_inner(packet_id, &mut reader)?;
        reader.finish()?;
        encode_inner(&packet)?;
        Ok::<_, String>(packet)
    })
    .ok()
    .and_then(std::result::Result::ok)
    .unwrap_or(P::Unknown)
}

fn encode_inner(packet: &P) -> Result<Vec<u8>> {
    match packet {
        P::CAcknowledgeBlockChange(p) => {let mut w=PacketWriter::new(ids::BLOCK_CHANGED_ACK);w.varint(p.sequence_id);Ok(w.finish())},
        P::CActionBar(p) => {let mut w=PacketWriter::new(ids::SET_ACTION_BAR_TEXT);component(&mut w,&p.action_bar)?;Ok(w.finish())},
        P::CSetBlockDestroyStage(p) => {let mut w=PacketWriter::new(ids::BLOCK_DESTRUCTION);w.varint(p.entity_id);pos(&mut w,p.location)?;w.u8(p.destroy_stage);Ok(w.finish())},
        P::CBlockEntityData(p) => {let mut w=PacketWriter::new(ids::BLOCK_ENTITY_DATA);pos(&mut w,p.location)?;w.varint(p.r_type);nbt_bytes(&mut w,&p.nbt_data)?;Ok(w.finish())},
        P::CBlockEvent(p) => {let mut w=PacketWriter::new(ids::BLOCK_EVENT);pos(&mut w,p.location)?;w.u8(p.action_id);w.u8(p.action_parameter);w.varint(p.block_type);Ok(w.finish())},
        P::CBlockUpdate(p) => {ensure((-33_554_432..33_554_432).contains(&p.location.0) && (-2048..2048).contains(&p.location.1) && (-33_554_432..33_554_432).contains(&p.location.2), "block position out of range")?;Ok(calcite_protocol::play::block_update(calcite_protocol::play::pack_position([p.location.0,p.location.1,p.location.2]),p.state_id))},
        P::CCenterChunk(p) => {let mut w=PacketWriter::new(ids::SET_CHUNK_CACHE_CENTER);w.varint(p.chunk_x);w.varint(p.chunk_z);Ok(w.finish())},
        P::CChangeDifficulty(p) => {let mut w=PacketWriter::new(ids::CHANGE_DIFFICULTY);ensure(p.difficulty < 4,"invalid difficulty")?;w.u8(p.difficulty);w.bool(p.locked);Ok(w.finish())},
        P::CChunkBatchEnd(p) => {let mut w=PacketWriter::new(ids::CHUNK_BATCH_FINISHED);w.varint(p.batch_size);Ok(w.finish())},
        P::CClearTitle(p) => Ok(calcite_protocol::play::clear_titles(p.reset)),
        P::CCloseContainer(p) => {let mut w=PacketWriter::new(ids::CONTAINER_CLOSE);w.varint(p.sync_id);Ok(w.finish())},
        P::CCombatDeath(p) => {let mut w=PacketWriter::new(ids::PLAYER_COMBAT_KILL);w.varint(p.player_id);component(&mut w,&p.message)?;Ok(w.finish())},
        P::CCombatEnd(p) => {let mut w=PacketWriter::new(ids::PLAYER_COMBAT_END);w.varint(p.duration_ticks);Ok(w.finish())},
        P::CPlayCookieRequest(p) => {let mut w=PacketWriter::new(ids::COOKIE_REQUEST);identifier(&mut w,&p.key)?;Ok(w.finish())},
        P::CCustomPayload(p) => {let mut w=PacketWriter::new(ids::CUSTOM_PAYLOAD);ensure(p.data.len()<=1_048_576,"custom payload too large")?;identifier(&mut w,&p.channel)?;w.bytes(&p.data);Ok(w.finish())},
        P::CDeleteChat(p) => {let mut w=PacketWriter::new(ids::DELETE_CHAT);w.varint(p.signature_id);ensure(p.signature_id>=0,"invalid signature ID")?;if p.signature_id==0 { let s=p.signature.as_deref().ok_or("missing signature")?;ensure(s.len()==256,"signature must have 256 bytes")?;w.bytes(s); } else {ensure(p.signature.is_none(),"unexpected signature")?;}Ok(w.finish())},
        P::CPlayDisconnect(p) => {let mut w=PacketWriter::new(ids::DISCONNECT);component(&mut w,&p.reason)?;Ok(w.finish())},
        P::CDisguisedChatMessage(p) => {let mut w=PacketWriter::new(ids::DISGUISED_CHAT);component(&mut w,&p.message)?;ensure(p.chat_type>=0 && p.chat_type<i32::MAX,"invalid registry holder")?;w.varint(p.chat_type+1);component(&mut w,&p.sender_name)?;optional(&mut w,p.target_name.as_ref(),|w,v| component(w,v))?;Ok(w.finish())},
        P::CDisplayObjective(p) => {let mut w=PacketWriter::new(ids::SET_DISPLAY_OBJECTIVE);ensure((0..=18).contains(&p.position),"invalid objective slot")?;w.varint(p.position);text(&mut w,&p.score_name)?;Ok(w.finish())},
        P::CEntityAnimation(p) => {let mut w=PacketWriter::new(ids::ANIMATE);ensure(p.animation<=5,"invalid entity animation")?;w.varint(p.entity_id);w.u8(p.animation);Ok(w.finish())},
        P::CEntityStatus(p) => {let mut w=PacketWriter::new(ids::ENTITY_EVENT);w.i32(p.entity_id);w.u8(p.entity_status);Ok(w.finish())},
        P::CEntityVelocity(p) => {let mut w=PacketWriter::new(ids::SET_ENTITY_MOTION);w.varint(p.entity_id);v26_4::lp_write(&mut w,&p.velocity)?;Ok(w.finish())},
        P::CGameEvent(p) => {let mut w=PacketWriter::new(ids::GAME_EVENT);ensure(p.event<=13,"invalid game event")?;w.u8(p.event);w.f32(p.value);Ok(w.finish())},
        P::CGameRuleValues(p) => {let mut w=PacketWriter::new(ids::GAME_RULE_VALUES);count(&mut w,p.rules.len())?;for (a,b) in &p.rules {text(&mut w,a)?;text(&mut w,b)?;}Ok(w.finish())},
        P::CHeadRot(p) => {let mut w=PacketWriter::new(ids::ROTATE_HEAD);w.varint(p.entity_id);w.u8(p.head_yaw);Ok(w.finish())},
        P::CHurtAnimation(p) => {let mut w=PacketWriter::new(ids::HURT_ANIMATION);w.varint(p.entity_id);w.f32(p.yaw);Ok(w.finish())},
        P::CInitializeWorldBorder(p) => {let mut w=PacketWriter::new(ids::INITIALIZE_BORDER);w.f64(p.x);w.f64(p.z);w.f64(p.old_diameter);w.f64(p.new_diameter);w.varlong(p.speed);w.varint(p.portal_teleport_boundary);w.varint(p.warning_blocks);w.varint(p.warning_time);Ok(w.finish())},
        P::CItemCooldown(p) => {let mut w=PacketWriter::new(ids::COOLDOWN);identifier(&mut w,&p.group)?;w.varint(p.cooldown);Ok(w.finish())},
        P::CKeepAlive(p) => Ok(calcite_protocol::play::keep_alive(p.keep_alive_id)),
        P::CLevelEvent(p) => {let mut w=PacketWriter::new(ids::LEVEL_EVENT);w.i32(p.event);pos(&mut w,p.location)?;w.i32(p.data);w.bool(p.disable_relative_volume);Ok(w.finish())},
        P::CMoveVehicle(p) => {let mut w=PacketWriter::new(ids::MOVE_VEHICLE);w.f64(p.x);w.f64(p.y);w.f64(p.z);w.f32(p.yaw);w.f32(p.pitch);Ok(w.finish())},
        P::COpenBook(p) => {let mut w=PacketWriter::new(ids::OPEN_BOOK);ensure((0..2).contains(&p.hand),"invalid hand")?;w.varint(p.hand);Ok(w.finish())},
        P::COpenMountScreen(p) => {let mut w=PacketWriter::new(ids::MOUNT_SCREEN_OPEN);w.varint(i32::from(p.window_id));w.varint(p.slot_count);w.i32(p.entity_id);Ok(w.finish())},
        P::COpenScreen(p) => {let mut w=PacketWriter::new(ids::OPEN_SCREEN);w.varint(p.sync_id);w.varint(p.window_type);component(&mut w,&p.window_title)?;Ok(w.finish())},
        P::COpenSignEditor(p) => {let mut w=PacketWriter::new(ids::OPEN_SIGN_EDITOR);pos(&mut w,p.location)?;w.varint(if p.is_front_text {0} else {1});Ok(w.finish())},
        P::CPlayPing(p) => {let mut w=PacketWriter::new(ids::PING);w.i32(p.id);Ok(w.finish())},
        P::CPingResponse(p) => {let mut w=PacketWriter::new(ids::PONG_RESPONSE);w.i64(p.payload);Ok(w.finish())},
        P::CPlayerAbilities(p) => {let mut w=PacketWriter::new(ids::PLAYER_ABILITIES);ensure(p.flags & !15==0,"invalid ability flags")?;w.u8(p.flags);w.f32(p.flying_speed);w.f32(p.field_of_view);Ok(w.finish())},
        P::CPlayerLookAt(p) => {let mut w=PacketWriter::new(ids::PLAYER_LOOK_AT);ensure((0..2).contains(&p.from_anchor) && p.entity.as_ref().is_none_or(|(_,anchor)| (0..2).contains(anchor)),"invalid entity anchor")?;w.varint(p.from_anchor);w.f64(p.target_x);w.f64(p.target_y);w.f64(p.target_z);optional(&mut w,p.entity.as_ref(),|w,(id,anchor)| {w.varint(*id).varint(*anchor);Ok(())})?;Ok(w.finish())},
        P::CPlayerPosition(p) => {let mut w=PacketWriter::new(ids::PLAYER_POSITION);w.varint(p.teleport_id);vec3(&mut w,p.position);vec3(&mut w,p.delta);w.f32(p.yaw);w.f32(p.pitch);v26_4::relatives_write(&mut w,&p.relatives)?;Ok(w.finish())},
        P::CRemovePlayerInfo(p) => {let mut w=PacketWriter::new(ids::PLAYER_INFO_REMOVE);count(&mut w,p.players.len())?;for v in &p.players {uuid(&mut w,v);}Ok(w.finish())},
        P::CPlayerRotation(p) => {let mut w=PacketWriter::new(ids::PLAYER_ROTATION);w.f32(p.yaw);w.bool(false);w.f32(p.pitch);w.bool(false);Ok(w.finish())},
        P::CPlayerSpawnPosition(p) => {let mut w=PacketWriter::new(ids::SET_DEFAULT_SPAWN_POSITION);identifier(&mut w,&p.dimension_name)?;pos(&mut w,p.location)?;w.f32(p.yaw);w.f32(p.pitch);Ok(w.finish())},
        P::CPostEffects(p) => {let mut w=PacketWriter::new(ids::POST_EFFECTS);count(&mut w,p.effects.len())?;for v in &p.effects {identifier(&mut w,v)?;}Ok(w.finish())},
        P::CProjectilePower(p) => {let mut w=PacketWriter::new(ids::PROJECTILE_POWER);w.varint(p.entity_id);w.f64(p.x_power);ensure(p.y_power==0.0,"26.4 omits y_power")?;ensure(p.z_power==0.0,"26.4 omits z_power")?;Ok(w.finish())},
        P::CRecipeBookAdd(p) => {let mut w=PacketWriter::new(ids::RECIPE_BOOK_ADD);w.varint(0);w.bool(p.replace);Ok(w.finish())},
        P::CRecipeBookRemove(p) => {let mut w=PacketWriter::new(ids::RECIPE_BOOK_REMOVE);count(&mut w,p.recipes.len())?;for v in &p.recipes {w.varint(*v);}Ok(w.finish())},
        P::CRecipeBookSettings(p) => {let mut w=PacketWriter::new(ids::RECIPE_BOOK_SETTINGS);w.bool(p.crafting_open);w.bool(p.crafting_filtering);w.bool(p.furnace_open);w.bool(p.furnace_filtering);w.bool(p.blast_furnace_open);w.bool(p.blast_furnace_filtering);w.bool(p.smoker_open);w.bool(p.smoker_filtering);Ok(w.finish())},
        P::CRemoveEntities(p) => {let mut w=PacketWriter::new(ids::REMOVE_ENTITIES);count(&mut w,p.entity_ids.len())?;for v in &p.entity_ids {w.varint(*v);}Ok(w.finish())},
        P::CRemoveMobEffect(p) => {let mut w=PacketWriter::new(ids::REMOVE_MOB_EFFECT);w.varint(p.entity_id);w.varint(p.effect_id);Ok(w.finish())},
        P::CRemoveResourcePack(p) => {let mut w=PacketWriter::new(ids::RESOURCE_PACK_POP);optional(&mut w,p.uuid.as_ref(),|w,v| {uuid(w,v);Ok(())})?;Ok(w.finish())},
        P::CResetScore(p) => {ensure(p.entity_name.len()<=32767 && p.objective_name.as_ref().is_none_or(|s|s.len()<=32767), "scoreboard string too long")?;Ok(calcite_protocol::play::reset_score(&p.entity_name,p.objective_name.as_deref()))},
        P::CRespawn(p) => {let mut w=PacketWriter::new(ids::RESPAWN);ensure(p.data_kept & !3 == 0,"invalid respawn flags")?;v26_4::spawn_write(&mut w,&p.player_spawn_info)?;w.u8(p.data_kept);Ok(w.finish())},
        P::CSelectAdvancementsTab(p) => {let mut w=PacketWriter::new(ids::SELECT_ADVANCEMENTS_TAB);optional(&mut w,p.tab_id.as_ref(),|w,v| identifier(w,v))?;Ok(w.finish())},
        P::CSetBorderCenter(p) => Ok(calcite_protocol::play::set_border_center(p.x,p.z)),
        P::CSetBorderLerpSize(p) => Ok(calcite_protocol::play::set_border_lerp_size(p.old_diameter,p.new_diameter,p.speed)),
        P::CSetBorderSize(p) => Ok(calcite_protocol::play::set_border_size(p.diameter)),
        P::CSetBorderWarningDelay(p) => Ok(calcite_protocol::play::set_border_warning_delay(p.warning_time)),
        P::CSetBorderWarningDistance(p) => Ok(calcite_protocol::play::set_border_warning_distance(p.warning_blocks)),
        P::CSetCamera(p) => {let mut w=PacketWriter::new(ids::SET_CAMERA);w.varint(p.camera_id);Ok(w.finish())},
        P::CSetChunkCacheRadius(p) => {let mut w=PacketWriter::new(ids::SET_CHUNK_CACHE_RADIUS);w.varint(p.radius);Ok(w.finish())},
        P::CSetContainerContent(p) => {let mut w=PacketWriter::new(ids::CONTAINER_SET_CONTENT);w.varint(p.window_id);w.varint(p.state_id);count(&mut w,p.slot_data.len())?;for v in &p.slot_data {item(&mut w,v)?;}item(&mut w,&p.carried_item)?;Ok(w.finish())},
        P::CSetContainerProperty(p) => Ok(calcite_protocol::play::container_set_data(p.window_id,i16::try_from(p.property).map_err(|_| "short out of range")?,i16::try_from(p.value).map_err(|_| "short out of range")?)),
        P::CSetContainerSlot(p) => {let mut w=PacketWriter::new(ids::CONTAINER_SET_SLOT);w.varint(i32::from(p.window_id));w.varint(p.state_id);w.i16(i16::try_from(p.slot).map_err(|_| "short out of range")?);item(&mut w,&p.slot_data)?;Ok(w.finish())},
        P::CSetCursorItem(p) => {let mut w=PacketWriter::new(ids::SET_CURSOR_ITEM);item(&mut w,&p.stack)?;Ok(w.finish())},
        P::CSetEntityLink(p) => {let mut w=PacketWriter::new(ids::SET_ENTITY_LINK);w.i32(p.attached_entity_id);w.i32(p.holding_entity_id);ensure(p.leash,"26.4 has only leash links")?;Ok(w.finish())},
        P::CSetExperience(p) => {let mut w=PacketWriter::new(ids::SET_EXPERIENCE);w.f32(p.progress);w.varint(p.level);w.varint(p.total_experience);Ok(w.finish())},
        P::CSetHealth(p) => {let mut w=PacketWriter::new(ids::SET_HEALTH);w.f32(p.health);w.varint(p.food);w.f32(p.food_saturation);Ok(w.finish())},
        P::CSetPassengers(p) => {let mut w=PacketWriter::new(ids::SET_PASSENGERS);w.varint(p.entity_id);count(&mut w,p.passengers.len())?;for v in &p.passengers {w.varint(*v);}Ok(w.finish())},
        P::CSetPlayerInventory(p) => {let mut w=PacketWriter::new(ids::SET_PLAYER_INVENTORY);w.varint(p.slot);item(&mut w,&p.item)?;Ok(w.finish())},
        P::CSetSimulationDistance(p) => {let mut w=PacketWriter::new(ids::SET_SIMULATION_DISTANCE);w.varint(p.simulation_distance);Ok(w.finish())},
        P::CTitleText(p) => {let mut w=PacketWriter::new(ids::SET_TITLE_TEXT);component(&mut w,&p.title)?;Ok(w.finish())},
        P::CTitleAnimation(p) => Ok(calcite_protocol::play::set_titles_animation(p.fade_in_ticks,p.stay_ticks,p.fade_out_ticks)),
        P::CSpawnEntity(p) => {let mut w=PacketWriter::new(ids::ADD_ENTITY);w.varint(p.entity_id);uuid(&mut w,&p.entity_uuid);w.varint(p.r_type);vec3(&mut w,p.position);v26_4::lp_write(&mut w,&p.velocity)?;w.u8(p.pitch);w.u8(p.yaw);w.u8(p.head_yaw);w.varint(p.data);Ok(w.finish())},
        P::CStoreCookie(p) => {let mut w=PacketWriter::new(ids::STORE_COOKIE);ensure(p.payload.len()<=5120,"cookie too large")?;identifier(&mut w,&p.key)?;blob(&mut w,&p.payload)?;Ok(w.finish())},
        P::CSubtitle(p) => {let mut w=PacketWriter::new(ids::SET_SUBTITLE_TEXT);component(&mut w,&p.subtitle)?;Ok(w.finish())},
        P::CTabList(p) => {let mut w=PacketWriter::new(ids::TAB_LIST);component(&mut w,&p.header)?;component(&mut w,&p.footer)?;Ok(w.finish())},
        P::CTagQueryResponse(p) => {let mut w=PacketWriter::new(ids::TAG_QUERY);w.varint(p.transaction_id);nbt_bytes(&mut w,&p.nbt_bytes)?;Ok(w.finish())},
        P::CTakeItemEntity(p) => {let mut w=PacketWriter::new(ids::TAKE_ITEM_ENTITY);w.varint(p.entity_id);w.varint(p.collector_entity_id);w.varint(p.stack_amount);Ok(w.finish())},
        P::CTeleportEntity(p) => {let mut w=PacketWriter::new(ids::TELEPORT_ENTITY);w.varint(p.entity_id);vec3(&mut w,p.position);vec3(&mut w,p.delta);w.f32(p.yaw);w.f32(p.pitch);v26_4::relatives_write(&mut w,&p.relatives)?;w.bool(p.on_ground);Ok(w.finish())},
        P::CTickingState(p) => {let mut w=PacketWriter::new(ids::TICKING_STATE);w.f32(p.tick_rate);w.bool(p.is_frozen);Ok(w.finish())},
        P::CTickingStep(p) => {let mut w=PacketWriter::new(ids::TICKING_STEP);w.varint(p.tick_steps);Ok(w.finish())},
        P::CTransfer(p) => {let mut w=PacketWriter::new(ids::TRANSFER);ensure((0..=65535).contains(&p.port),"invalid transfer port")?;text(&mut w,&p.host)?;w.varint(p.port);w.varint(0);Ok(w.finish())},
        P::CUpdateEntityRot(p) => {let mut w=PacketWriter::new(ids::MOVE_ENTITY_ROT);w.varint(p.entity_id);w.bool(p.on_ground);w.u8(p.yaw);w.u8(p.pitch);Ok(w.finish())},
        P::CUpdateMobEffect(p) => {let mut w=PacketWriter::new(ids::UPDATE_MOB_EFFECT);ensure(p.flags & !7 == 0,"invalid effect flags")?;w.varint(p.entity_id);w.varint(p.effect_id);w.varint(p.amplifier);w.varint(p.duration);w.u8(p.flags);Ok(w.finish())},
        P::CUpdateRecipes(p) => {let mut w=PacketWriter::new(ids::UPDATE_RECIPES);w.bytes(&p.raw_data);Ok(w.finish())},
        P::CWorldEvent(p) => {let mut w=PacketWriter::new(ids::LEVEL_EVENT);w.i32(p.event);pos(&mut w,p.location)?;w.i32(p.data);w.bool(p.disable_relative_volume);Ok(w.finish())},
        P::CBundleDelimiter => Ok(PacketWriter::new(ids::BUNDLE_DELIMITER).finish()),
        P::CChunkBatchStart => Ok(PacketWriter::new(ids::CHUNK_BATCH_START).finish()),
        P::CPlayClearDialog => Ok(PacketWriter::new(ids::CLEAR_DIALOG).finish()),
        P::CCombatEnter => Ok(PacketWriter::new(ids::PLAYER_COMBAT_ENTER).finish()),
        P::CLowDiskSpaceWarning => Ok(PacketWriter::new(ids::LOW_DISK_SPACE_WARNING).finish()),
        P::CStartConfiguration => Ok(PacketWriter::new(ids::START_CONFIGURATION).finish()),
        P::CAddResourcePack(p) => {let mut w=PacketWriter::new(ids::RESOURCE_PACK_PUSH);structured::resource_pack_write(&mut w,p)?;Ok(w.finish())},
        P::CAwardStats(p) => {let mut w=PacketWriter::new(ids::AWARD_STATS);structured::stats_write(&mut w,p)?;Ok(w.finish())},
        P::CBossEvent(p) => {let mut w=PacketWriter::new(ids::BOSS_EVENT);structured::boss_write(&mut w,p)?;Ok(w.finish())},
        P::CChunksBiomes(p) => {let mut w=PacketWriter::new(ids::CHUNKS_BIOMES);structured::biomes_write(&mut w,p)?;Ok(w.finish())},
        P::CCommandSuggestions(p) => {let mut w=PacketWriter::new(ids::COMMAND_SUGGESTIONS);structured::suggestions_write(&mut w,p)?;Ok(w.finish())},
        P::CCommands(p) => {let mut w=PacketWriter::new(ids::COMMANDS);structured::commands_write(&mut w,p)?;Ok(w.finish())},
        P::CCustomChatCompletions(p) => {let mut w=PacketWriter::new(ids::CUSTOM_CHAT_COMPLETIONS);structured::completions_write(&mut w,p)?;Ok(w.finish())},
        P::CPlayCustomReportDetails(p) => {let mut w=PacketWriter::new(ids::CUSTOM_REPORT_DETAILS);structured::details_write(&mut w,p)?;Ok(w.finish())},
        P::CDamageEvent(p) => {let mut w=PacketWriter::new(ids::DAMAGE_EVENT);structured::damage_write(&mut w,p)?;Ok(w.finish())},
        P::CDebugBlockValue(p) => {let mut w=PacketWriter::new(ids::DEBUG_BLOCK_VALUE);structured::debug_block_write(&mut w,p)?;Ok(w.finish())},
        P::CDebugChunkValue(p) => {let mut w=PacketWriter::new(ids::DEBUG_CHUNK_VALUE);structured::debug_chunk_write(&mut w,p)?;Ok(w.finish())},
        P::CDebugEntityValue(p) => {let mut w=PacketWriter::new(ids::DEBUG_ENTITY_VALUE);structured::debug_entity_write(&mut w,p)?;Ok(w.finish())},
        P::CDebugEvent(p) => {let mut w=PacketWriter::new(ids::DEBUG_EVENT);structured::debug_event_write(&mut w,p)?;Ok(w.finish())},
        P::CDebugSample(p) => {let mut w=PacketWriter::new(ids::DEBUG_SAMPLE);structured::debug_sample_write(&mut w,p)?;Ok(w.finish())},
        P::CSetEntityMetadata(p) => {let mut w=PacketWriter::new(ids::SET_ENTITY_DATA);structured::metadata_write(&mut w,p)?;Ok(w.finish())},
        P::CEntitySoundEffect(p) => {let mut w=PacketWriter::new(ids::SOUND_ENTITY);structured::entity_sound_write(&mut w,p)?;Ok(w.finish())},
        P::CExplosion(p) => {let mut w=PacketWriter::new(ids::EXPLODE);structured::explosion_write(&mut w,p)?;Ok(w.finish())},
        P::CGameTestHighlightPos(p) => {let mut w=PacketWriter::new(ids::GAME_TEST_HIGHLIGHT_POS);structured::highlight_write(&mut w,p)?;Ok(w.finish())},
        P::CLightUpdate(p) => {let mut w=PacketWriter::new(ids::LIGHT_UPDATE);structured::light_write(&mut w,p)?;Ok(w.finish())},
        P::CLogin(p) => {let mut w=PacketWriter::new(ids::LOGIN);structured::login_write(&mut w,p)?;Ok(w.finish())},
        P::CMapItemData(p) => {let mut w=PacketWriter::new(ids::MAP_ITEM_DATA);structured::map_write(&mut w,p)?;Ok(w.finish())},
        P::CMerchantOffers(p) => {let mut w=PacketWriter::new(ids::MERCHANT_OFFERS);structured::merchant_write(&mut w,p)?;Ok(w.finish())},
        P::CMoveMinecartAlongTrack(p) => {let mut w=PacketWriter::new(ids::MOVE_MINECART_ALONG_TRACK);structured::minecart_write(&mut w,p)?;Ok(w.finish())},
        P::CMultiBlockUpdate(p) => {let mut w=PacketWriter::new(ids::SECTION_BLOCKS_UPDATE);structured::multi_block_write(&mut w,p)?;Ok(w.finish())},
        P::CParticle(p) => {let mut w=PacketWriter::new(ids::LEVEL_PARTICLES);structured::particle_write(&mut w,p)?;Ok(w.finish())},
        P::CPlaceGhostRecipe(p) => {let mut w=PacketWriter::new(ids::PLACE_GHOST_RECIPE);structured::ghost_write(&mut w,p)?;Ok(w.finish())},
        P::CPlayerChatMessage(p) => {let mut w=PacketWriter::new(ids::PLAYER_CHAT);structured::chat_write(&mut w,p)?;Ok(w.finish())},
        P::CPlayerInfoUpdate(p) => {let mut w=PacketWriter::new(ids::PLAYER_INFO_UPDATE);structured::player_info_write(&mut w,p)?;Ok(w.finish())},
        P::CServerData(p) => {let mut w=PacketWriter::new(ids::SERVER_DATA);structured::server_data_write(&mut w,p)?;Ok(w.finish())},
        P::CPlayServerLinks(p) => {let mut w=PacketWriter::new(ids::SERVER_LINKS);structured::links_write(&mut w,p)?;Ok(w.finish())},
        P::CSetEquipment(p) => {let mut w=PacketWriter::new(ids::SET_EQUIPMENT);structured::equipment_write(&mut w,p)?;Ok(w.finish())},
        P::CSetPlayerTeam(p) => {let mut w=PacketWriter::new(ids::SET_PLAYER_TEAM);structured::team_write(&mut w,p)?;Ok(w.finish())},
        P::CUpdateTime(p) => {let mut w=PacketWriter::new(ids::SET_TIME);structured::time_write(&mut w,p)?;Ok(w.finish())},
        P::CPlayShowDialog(p) => {let mut w=PacketWriter::new(ids::SHOW_DIALOG);structured::dialog_write(&mut w,p)?;Ok(w.finish())},
        P::CSoundEffect(p) => {let mut w=PacketWriter::new(ids::SOUND);structured::sound_write(&mut w,p)?;Ok(w.finish())},
        P::CStopSound(p) => {let mut w=PacketWriter::new(ids::STOP_SOUND);structured::stop_sound_write(&mut w,p)?;Ok(w.finish())},
        P::CTestInstanceBlockStatus(p) => {let mut w=PacketWriter::new(ids::TEST_INSTANCE_BLOCK_STATUS);structured::test_status_write(&mut w,p)?;Ok(w.finish())},
        P::CUnloadChunk(p) => {let mut w=PacketWriter::new(ids::FORGET_LEVEL_CHUNK);structured::unload_write(&mut w,p)?;Ok(w.finish())},
        P::CUpdateAdvancements(p) => {let mut w=PacketWriter::new(ids::UPDATE_ADVANCEMENTS);structured::advancements_write(&mut w,p)?;Ok(w.finish())},
        P::CUpdateAttributes(p) => {let mut w=PacketWriter::new(ids::UPDATE_ATTRIBUTES);structured::attributes_write(&mut w,p)?;Ok(w.finish())},
        P::CUpdateEntityPos(p) => {let mut w=PacketWriter::new(ids::MOVE_ENTITY_POS);structured::move_pos_write(&mut w,p)?;Ok(w.finish())},
        P::CUpdateEntityPosRot(p) => {let mut w=PacketWriter::new(ids::MOVE_ENTITY_POS_ROT);structured::move_pos_rot_write(&mut w,p)?;Ok(w.finish())},
        P::CUpdateObjectives(p) => {let mut w=PacketWriter::new(ids::SET_OBJECTIVE);structured::objective_write(&mut w,p)?;Ok(w.finish())},
        P::CUpdateScore(p) => {let mut w=PacketWriter::new(ids::SET_SCORE);structured::score_write(&mut w,p)?;Ok(w.finish())},
        P::CWaypoint(p) => {let mut w=PacketWriter::new(ids::WAYPOINT);structured::waypoint_write(&mut w,p)?;Ok(w.finish())},
        P::Unknown => Err("Unknown cannot be encoded as a Play packet".to_owned()),
        P::ConfigCConfigAddResourcePack(_) | P::ConfigCConfigClearDialog | P::ConfigCCodeOfConduct(_) | P::ConfigCConfigDisconnect(_) | P::ConfigCCookieRequest(_) | P::ConfigCConfigCustomReportDetails(_) | P::ConfigCFeatureFlags(_) | P::ConfigCFinishConfig | P::ConfigCKnownPacks(_) | P::ConfigCConfigPing(_) | P::ConfigCPluginMessage(_) | P::ConfigCConfigPostEffects(_) | P::ConfigCRegistryData(_) | P::ConfigCConfigRemoveResourcePack(_) | P::ConfigCConfigResetChat | P::ConfigCConfigServerLinks(_) | P::ConfigCConfigShowDialog(_) | P::ConfigCStoreCookie(_) | P::ConfigCTransfer(_) | P::ConfigCUpdateTags(_) | P::LoginCLoginCookieRequest(_) | P::LoginCLoginDisconnect(_) | P::LoginCLoginPluginRequest(_) | P::LoginCSetCompression(_) | P::StatusCPingResponse(_) | P::StatusCStatusResponse(_) => Err("non-Play packet rejected (c-encryption-request/c-login-success are Login, despite their c- prefix)".to_owned()),
    }
}

fn decode_inner(packet_id: i32, r: &mut R) -> Result<P> {
    match packet_id {
        ids::BLOCK_CHANGED_ACK => {
            let sequence_id = r.vi()?;
            Ok(P::CAcknowledgeBlockChange(wit::CAcknowledgeBlockChange {
                sequence_id,
            }))
        }
        ids::SET_ACTION_BAR_TEXT => {
            let action_bar = r.component()?;
            Ok(P::CActionBar(wit::CActionBar { action_bar }))
        }
        ids::BLOCK_DESTRUCTION => {
            let entity_id = r.vi()?;
            let location = r.pos()?;
            let destroy_stage = r.u8()?;
            Ok(P::CSetBlockDestroyStage(wit::CSetBlockDestroyStage {
                entity_id,
                location,
                destroy_stage,
            }))
        }
        ids::BLOCK_ENTITY_DATA => {
            let location = r.pos()?;
            let r_type = r.vi()?;
            let nbt_data = r.nbt_bytes()?;
            Ok(P::CBlockEntityData(wit::CBlockEntityData {
                location,
                r_type,
                nbt_data,
            }))
        }
        ids::BLOCK_EVENT => {
            let location = r.pos()?;
            let action_id = r.u8()?;
            let action_parameter = r.u8()?;
            let block_type = r.vi()?;
            Ok(P::CBlockEvent(wit::CBlockEvent {
                location,
                action_id,
                action_parameter,
                block_type,
            }))
        }
        ids::BLOCK_UPDATE => {
            let location = r.pos()?;
            let state_id = r.vi()?;
            Ok(P::CBlockUpdate(wit::CBlockUpdate { location, state_id }))
        }
        ids::SET_CHUNK_CACHE_CENTER => {
            let chunk_x = r.vi()?;
            let chunk_z = r.vi()?;
            Ok(P::CCenterChunk(wit::CCenterChunk { chunk_x, chunk_z }))
        }
        ids::CHANGE_DIFFICULTY => {
            let difficulty = r.u8()?;
            let locked = r.boolean()?;
            Ok(P::CChangeDifficulty(wit::CChangeDifficulty {
                difficulty,
                locked,
            }))
        }
        ids::CHUNK_BATCH_FINISHED => {
            let batch_size = r.vi()?;
            Ok(P::CChunkBatchEnd(wit::CChunkBatchEnd { batch_size }))
        }
        ids::CLEAR_TITLES => {
            let reset = r.boolean()?;
            Ok(P::CClearTitle(wit::CClearTitle { reset }))
        }
        ids::CONTAINER_CLOSE => {
            let sync_id = r.vi()?;
            Ok(P::CCloseContainer(wit::CCloseContainer { sync_id }))
        }
        ids::PLAYER_COMBAT_KILL => {
            let player_id = r.vi()?;
            let message = r.component()?;
            Ok(P::CCombatDeath(wit::CCombatDeath { player_id, message }))
        }
        ids::PLAYER_COMBAT_END => {
            let duration_ticks = r.vi()?;
            Ok(P::CCombatEnd(wit::CCombatEnd { duration_ticks }))
        }
        ids::COOKIE_REQUEST => {
            let key = r.id()?;
            Ok(P::CPlayCookieRequest(wit::CPlayCookieRequest { key }))
        }
        ids::CUSTOM_PAYLOAD => {
            let channel = r.id()?;
            let data = r.rest();
            Ok(P::CCustomPayload(wit::CCustomPayload { channel, data }))
        }
        ids::DELETE_CHAT => {
            let signature_id = r.vi()?;
            let signature = if signature_id == 0 {
                Some(r.take(256)?.to_vec())
            } else {
                None
            };
            Ok(P::CDeleteChat(wit::CDeleteChat {
                signature_id,
                signature,
            }))
        }
        ids::DISCONNECT => {
            let reason = r.component()?;
            Ok(P::CPlayDisconnect(wit::CPlayDisconnect { reason }))
        }
        ids::DISGUISED_CHAT => {
            let message = r.component()?;
            let chat_type = {
                let n = r.vi()?;
                ensure(n > 0, "inline chat holder not representable")?;
                n - 1
            };
            let sender_name = r.component()?;
            let target_name = r.optional(R::component)?;
            Ok(P::CDisguisedChatMessage(wit::CDisguisedChatMessage {
                message,
                chat_type,
                sender_name,
                target_name,
            }))
        }
        ids::SET_DISPLAY_OBJECTIVE => {
            let position = r.vi()?;
            let score_name = r.string()?;
            Ok(P::CDisplayObjective(wit::CDisplayObjective {
                position,
                score_name,
            }))
        }
        ids::ANIMATE => {
            let entity_id = r.vi()?;
            let animation = r.u8()?;
            Ok(P::CEntityAnimation(wit::CEntityAnimation {
                entity_id,
                animation,
            }))
        }
        ids::ENTITY_EVENT => {
            let entity_id = r.i32()?;
            let entity_status = r.u8()?;
            Ok(P::CEntityStatus(wit::CEntityStatus {
                entity_id,
                entity_status,
            }))
        }
        ids::SET_ENTITY_MOTION => {
            let entity_id = r.vi()?;
            let velocity = v26_4::lp_read(r)?;
            Ok(P::CEntityVelocity(wit::CEntityVelocity {
                entity_id,
                velocity,
            }))
        }
        ids::GAME_EVENT => {
            let event = r.u8()?;
            let value = r.f32()?;
            Ok(P::CGameEvent(wit::CGameEvent { event, value }))
        }
        ids::GAME_RULE_VALUES => {
            let rules = r.list(2, |r| Ok((r.string()?, r.string()?)))?;
            Ok(P::CGameRuleValues(wit::CGameRuleValues { rules }))
        }
        ids::ROTATE_HEAD => {
            let entity_id = r.vi()?;
            let head_yaw = r.u8()?;
            Ok(P::CHeadRot(wit::CHeadRot {
                entity_id,
                head_yaw,
            }))
        }
        ids::HURT_ANIMATION => {
            let entity_id = r.vi()?;
            let yaw = r.f32()?;
            Ok(P::CHurtAnimation(wit::CHurtAnimation { entity_id, yaw }))
        }
        ids::INITIALIZE_BORDER => {
            let x = r.f64()?;
            let z = r.f64()?;
            let old_diameter = r.f64()?;
            let new_diameter = r.f64()?;
            let speed = r.vl()?;
            let portal_teleport_boundary = r.vi()?;
            let warning_blocks = r.vi()?;
            let warning_time = r.vi()?;
            Ok(P::CInitializeWorldBorder(wit::CInitializeWorldBorder {
                x,
                z,
                old_diameter,
                new_diameter,
                speed,
                portal_teleport_boundary,
                warning_blocks,
                warning_time,
            }))
        }
        ids::COOLDOWN => {
            let group = r.id()?;
            let cooldown = r.vi()?;
            Ok(P::CItemCooldown(wit::CItemCooldown { group, cooldown }))
        }
        ids::KEEP_ALIVE => {
            let keep_alive_id = r.i64()?;
            Ok(P::CKeepAlive(wit::CKeepAlive { keep_alive_id }))
        }
        ids::LEVEL_EVENT => {
            let event = r.i32()?;
            let location = r.pos()?;
            let data = r.i32()?;
            let disable_relative_volume = r.boolean()?;
            Ok(P::CLevelEvent(wit::CLevelEvent {
                event,
                location,
                data,
                disable_relative_volume,
            }))
        }
        ids::MOVE_VEHICLE => {
            let x = r.f64()?;
            let y = r.f64()?;
            let z = r.f64()?;
            let yaw = r.f32()?;
            let pitch = r.f32()?;
            Ok(P::CMoveVehicle(wit::CMoveVehicle {
                x,
                y,
                z,
                yaw,
                pitch,
            }))
        }
        ids::OPEN_BOOK => {
            let hand = r.vi()?;
            Ok(P::COpenBook(wit::COpenBook { hand }))
        }
        ids::MOUNT_SCREEN_OPEN => {
            let window_id = u8::try_from(r.vi()?).map_err(|_| "container ID out of range")?;
            let slot_count = r.vi()?;
            let entity_id = r.i32()?;
            Ok(P::COpenMountScreen(wit::COpenMountScreen {
                window_id,
                slot_count,
                entity_id,
            }))
        }
        ids::OPEN_SCREEN => {
            let sync_id = r.vi()?;
            let window_type = r.vi()?;
            let window_title = r.component()?;
            Ok(P::COpenScreen(wit::COpenScreen {
                sync_id,
                window_type,
                window_title,
            }))
        }
        ids::OPEN_SIGN_EDITOR => {
            let location = r.pos()?;
            let is_front_text = {
                let n = r.vi()?;
                ensure(n == 0 || n == 1, "sign slot not representable")?;
                n == 0
            };
            Ok(P::COpenSignEditor(wit::COpenSignEditor {
                location,
                is_front_text,
            }))
        }
        ids::PING => {
            let id = r.i32()?;
            Ok(P::CPlayPing(wit::CPlayPing { id }))
        }
        ids::PONG_RESPONSE => {
            let payload = r.i64()?;
            Ok(P::CPingResponse(wit::CPingResponse { payload }))
        }
        ids::PLAYER_ABILITIES => {
            let flags = r.u8()?;
            let flying_speed = r.f32()?;
            let field_of_view = r.f32()?;
            Ok(P::CPlayerAbilities(wit::CPlayerAbilities {
                flags,
                flying_speed,
                field_of_view,
            }))
        }
        ids::PLAYER_LOOK_AT => {
            let from_anchor = r.vi()?;
            let target_x = r.f64()?;
            let target_y = r.f64()?;
            let target_z = r.f64()?;
            let entity = r.optional(|r| Ok((r.vi()?, r.vi()?)))?;
            Ok(P::CPlayerLookAt(wit::CPlayerLookAt {
                from_anchor,
                target_x,
                target_y,
                target_z,
                entity,
            }))
        }
        ids::PLAYER_POSITION => {
            let teleport_id = r.vi()?;
            let position = r.vec3()?;
            let delta = r.vec3()?;
            let yaw = r.f32()?;
            let pitch = r.f32()?;
            let relatives = v26_4::relatives_read(r)?;
            Ok(P::CPlayerPosition(wit::CPlayerPosition {
                teleport_id,
                position,
                delta,
                yaw,
                pitch,
                relatives,
            }))
        }
        ids::PLAYER_INFO_REMOVE => {
            let players = r.list(16, R::uuid)?;
            Ok(P::CRemovePlayerInfo(wit::CRemovePlayerInfo { players }))
        }
        ids::PLAYER_ROTATION => {
            let yaw = r.f32()?;
            ensure(!r.boolean()?, "relative rotation not representable")?;
            let pitch = r.f32()?;
            ensure(!r.boolean()?, "relative rotation not representable")?;
            Ok(P::CPlayerRotation(wit::CPlayerRotation { yaw, pitch }))
        }
        ids::SET_DEFAULT_SPAWN_POSITION => {
            let dimension_name = r.id()?;
            let location = r.pos()?;
            let yaw = r.f32()?;
            let pitch = r.f32()?;
            Ok(P::CPlayerSpawnPosition(wit::CPlayerSpawnPosition {
                dimension_name,
                location,
                yaw,
                pitch,
            }))
        }
        ids::POST_EFFECTS => {
            let effects = r.list(1, R::id)?;
            Ok(P::CPostEffects(wit::CPostEffects { effects }))
        }
        ids::PROJECTILE_POWER => {
            let entity_id = r.vi()?;
            let x_power = r.f64()?;
            let y_power = 0.0;
            let z_power = 0.0;
            Ok(P::CProjectilePower(wit::CProjectilePower {
                entity_id,
                x_power,
                y_power,
                z_power,
            }))
        }
        ids::RECIPE_BOOK_ADD => {
            ensure(r.vi()? == 0, "nonempty omitted list not representable")?;
            let replace = r.boolean()?;
            Ok(P::CRecipeBookAdd(wit::CRecipeBookAdd { replace }))
        }
        ids::RECIPE_BOOK_REMOVE => {
            let recipes = r.list(1, R::vi)?;
            Ok(P::CRecipeBookRemove(wit::CRecipeBookRemove { recipes }))
        }
        ids::RECIPE_BOOK_SETTINGS => {
            let crafting_open = r.boolean()?;
            let crafting_filtering = r.boolean()?;
            let furnace_open = r.boolean()?;
            let furnace_filtering = r.boolean()?;
            let blast_furnace_open = r.boolean()?;
            let blast_furnace_filtering = r.boolean()?;
            let smoker_open = r.boolean()?;
            let smoker_filtering = r.boolean()?;
            Ok(P::CRecipeBookSettings(wit::CRecipeBookSettings {
                crafting_open,
                crafting_filtering,
                furnace_open,
                furnace_filtering,
                blast_furnace_open,
                blast_furnace_filtering,
                smoker_open,
                smoker_filtering,
            }))
        }
        ids::REMOVE_ENTITIES => {
            let entity_ids = r.list(1, R::vi)?;
            Ok(P::CRemoveEntities(wit::CRemoveEntities { entity_ids }))
        }
        ids::REMOVE_MOB_EFFECT => {
            let entity_id = r.vi()?;
            let effect_id = r.vi()?;
            Ok(P::CRemoveMobEffect(wit::CRemoveMobEffect {
                entity_id,
                effect_id,
            }))
        }
        ids::RESOURCE_PACK_POP => {
            let uuid = r.optional(R::uuid)?;
            Ok(P::CRemoveResourcePack(wit::CRemoveResourcePack { uuid }))
        }
        ids::RESET_SCORE => {
            let entity_name = r.string()?;
            let objective_name = r.optional(R::string)?;
            Ok(P::CResetScore(wit::CResetScore {
                entity_name,
                objective_name,
            }))
        }
        ids::RESPAWN => {
            let player_spawn_info = v26_4::spawn_read(r)?;
            let data_kept = r.u8()?;
            Ok(P::CRespawn(wit::CRespawn {
                player_spawn_info,
                data_kept,
            }))
        }
        ids::SELECT_ADVANCEMENTS_TAB => {
            let tab_id = r.optional(R::id)?;
            Ok(P::CSelectAdvancementsTab(wit::CSelectAdvancementsTab {
                tab_id,
            }))
        }
        ids::SET_BORDER_CENTER => {
            let x = r.f64()?;
            let z = r.f64()?;
            Ok(P::CSetBorderCenter(wit::CSetBorderCenter { x, z }))
        }
        ids::SET_BORDER_LERP_SIZE => {
            let old_diameter = r.f64()?;
            let new_diameter = r.f64()?;
            let speed = r.vl()?;
            Ok(P::CSetBorderLerpSize(wit::CSetBorderLerpSize {
                old_diameter,
                new_diameter,
                speed,
            }))
        }
        ids::SET_BORDER_SIZE => {
            let diameter = r.f64()?;
            Ok(P::CSetBorderSize(wit::CSetBorderSize { diameter }))
        }
        ids::SET_BORDER_WARNING_DELAY => {
            let warning_time = r.vi()?;
            Ok(P::CSetBorderWarningDelay(wit::CSetBorderWarningDelay {
                warning_time,
            }))
        }
        ids::SET_BORDER_WARNING_DISTANCE => {
            let warning_blocks = r.vi()?;
            Ok(P::CSetBorderWarningDistance(
                wit::CSetBorderWarningDistance { warning_blocks },
            ))
        }
        ids::SET_CAMERA => {
            let camera_id = r.vi()?;
            Ok(P::CSetCamera(wit::CSetCamera { camera_id }))
        }
        ids::SET_CHUNK_CACHE_RADIUS => {
            let radius = r.vi()?;
            Ok(P::CSetChunkCacheRadius(wit::CSetChunkCacheRadius {
                radius,
            }))
        }
        ids::CONTAINER_SET_CONTENT => {
            let window_id = r.vi()?;
            let state_id = r.vi()?;
            let slot_data = r.list(1, R::item)?;
            let carried_item = r.item()?;
            Ok(P::CSetContainerContent(wit::CSetContainerContent {
                window_id,
                state_id,
                slot_data,
                carried_item,
            }))
        }
        ids::CONTAINER_SET_DATA => {
            let window_id = r.vi()?;
            let property = r.i16()?;
            let value = r.i16()?;
            Ok(P::CSetContainerProperty(wit::CSetContainerProperty {
                window_id,
                property,
                value,
            }))
        }
        ids::CONTAINER_SET_SLOT => {
            let window_id = u8::try_from(r.vi()?).map_err(|_| "container ID out of range")?;
            let state_id = r.vi()?;
            let slot = r.i16()?;
            let slot_data = r.item()?;
            Ok(P::CSetContainerSlot(wit::CSetContainerSlot {
                window_id,
                state_id,
                slot,
                slot_data,
            }))
        }
        ids::SET_CURSOR_ITEM => {
            let stack = r.item()?;
            Ok(P::CSetCursorItem(wit::CSetCursorItem { stack }))
        }
        ids::SET_ENTITY_LINK => {
            let attached_entity_id = r.i32()?;
            let holding_entity_id = r.i32()?;
            let leash = true;
            Ok(P::CSetEntityLink(wit::CSetEntityLink {
                attached_entity_id,
                holding_entity_id,
                leash,
            }))
        }
        ids::SET_EXPERIENCE => {
            let progress = r.f32()?;
            let level = r.vi()?;
            let total_experience = r.vi()?;
            Ok(P::CSetExperience(wit::CSetExperience {
                progress,
                level,
                total_experience,
            }))
        }
        ids::SET_HEALTH => {
            let health = r.f32()?;
            let food = r.vi()?;
            let food_saturation = r.f32()?;
            Ok(P::CSetHealth(wit::CSetHealth {
                health,
                food,
                food_saturation,
            }))
        }
        ids::SET_PASSENGERS => {
            let entity_id = r.vi()?;
            let passengers = r.list(1, R::vi)?;
            Ok(P::CSetPassengers(wit::CSetPassengers {
                entity_id,
                passengers,
            }))
        }
        ids::SET_PLAYER_INVENTORY => {
            let slot = r.vi()?;
            let item = r.item()?;
            Ok(P::CSetPlayerInventory(wit::CSetPlayerInventory {
                slot,
                item,
            }))
        }
        ids::SET_SIMULATION_DISTANCE => {
            let simulation_distance = r.vi()?;
            Ok(P::CSetSimulationDistance(wit::CSetSimulationDistance {
                simulation_distance,
            }))
        }
        ids::SET_TITLE_TEXT => {
            let title = r.component()?;
            Ok(P::CTitleText(wit::CTitleText { title }))
        }
        ids::SET_TITLES_ANIMATION => {
            let fade_in_ticks = r.i32()?;
            let stay_ticks = r.i32()?;
            let fade_out_ticks = r.i32()?;
            Ok(P::CTitleAnimation(wit::CTitleAnimation {
                fade_in_ticks,
                stay_ticks,
                fade_out_ticks,
            }))
        }
        ids::ADD_ENTITY => {
            let entity_id = r.vi()?;
            let entity_uuid = r.uuid()?;
            let r_type = r.vi()?;
            let position = r.vec3()?;
            let velocity = v26_4::lp_read(r)?;
            let pitch = r.u8()?;
            let yaw = r.u8()?;
            let head_yaw = r.u8()?;
            let data = r.vi()?;
            Ok(P::CSpawnEntity(wit::CSpawnEntity {
                entity_id,
                entity_uuid,
                r_type,
                position,
                velocity,
                pitch,
                yaw,
                head_yaw,
                data,
            }))
        }
        ids::STORE_COOKIE => {
            let key = r.id()?;
            let payload = r.blob()?;
            Ok(P::CStoreCookie(wit::CStoreCookie { key, payload }))
        }
        ids::SET_SUBTITLE_TEXT => {
            let subtitle = r.component()?;
            Ok(P::CSubtitle(wit::CSubtitle { subtitle }))
        }
        ids::TAB_LIST => {
            let header = r.component()?;
            let footer = r.component()?;
            Ok(P::CTabList(wit::CTabList { header, footer }))
        }
        ids::TAG_QUERY => {
            let transaction_id = r.vi()?;
            let nbt_bytes = r.nbt_bytes()?;
            Ok(P::CTagQueryResponse(wit::CTagQueryResponse {
                transaction_id,
                nbt_bytes,
            }))
        }
        ids::TAKE_ITEM_ENTITY => {
            let entity_id = r.vi()?;
            let collector_entity_id = r.vi()?;
            let stack_amount = r.vi()?;
            Ok(P::CTakeItemEntity(wit::CTakeItemEntity {
                entity_id,
                collector_entity_id,
                stack_amount,
            }))
        }
        ids::TELEPORT_ENTITY => {
            let entity_id = r.vi()?;
            let position = r.vec3()?;
            let delta = r.vec3()?;
            let yaw = r.f32()?;
            let pitch = r.f32()?;
            let relatives = v26_4::relatives_read(r)?;
            let on_ground = r.boolean()?;
            Ok(P::CTeleportEntity(wit::CTeleportEntity {
                entity_id,
                position,
                delta,
                yaw,
                pitch,
                relatives,
                on_ground,
            }))
        }
        ids::TICKING_STATE => {
            let tick_rate = r.f32()?;
            let is_frozen = r.boolean()?;
            Ok(P::CTickingState(wit::CTickingState {
                tick_rate,
                is_frozen,
            }))
        }
        ids::TICKING_STEP => {
            let tick_steps = r.vi()?;
            Ok(P::CTickingStep(wit::CTickingStep { tick_steps }))
        }
        ids::TRANSFER => {
            let host = r.string()?;
            let port = r.vi()?;
            ensure(r.vi()? == 0, "nonempty omitted list not representable")?;
            Ok(P::CTransfer(wit::CTransfer { host, port }))
        }
        ids::MOVE_ENTITY_ROT => {
            let entity_id = r.vi()?;
            let on_ground = r.boolean()?;
            let yaw = r.u8()?;
            let pitch = r.u8()?;
            Ok(P::CUpdateEntityRot(wit::CUpdateEntityRot {
                entity_id,
                on_ground,
                yaw,
                pitch,
            }))
        }
        ids::UPDATE_MOB_EFFECT => {
            let entity_id = r.vi()?;
            let effect_id = r.vi()?;
            let amplifier = r.vi()?;
            let duration = r.vi()?;
            let flags = r.u8()?;
            Ok(P::CUpdateMobEffect(wit::CUpdateMobEffect {
                entity_id,
                effect_id,
                amplifier,
                duration,
                flags,
            }))
        }
        ids::UPDATE_RECIPES => {
            let raw_data = r.rest();
            Ok(P::CUpdateRecipes(wit::CUpdateRecipes { raw_data }))
        }
        ids::BUNDLE_DELIMITER => Ok(P::CBundleDelimiter),
        ids::CHUNK_BATCH_START => Ok(P::CChunkBatchStart),
        ids::CLEAR_DIALOG => Ok(P::CPlayClearDialog),
        ids::PLAYER_COMBAT_ENTER => Ok(P::CCombatEnter),
        ids::LOW_DISK_SPACE_WARNING => Ok(P::CLowDiskSpaceWarning),
        ids::START_CONFIGURATION => Ok(P::CStartConfiguration),
        ids::RESOURCE_PACK_PUSH => Ok(P::CAddResourcePack(structured::resource_pack_read(r)?)),
        ids::AWARD_STATS => Ok(P::CAwardStats(structured::stats_read(r)?)),
        ids::BOSS_EVENT => Ok(P::CBossEvent(structured::boss_read(r)?)),
        ids::CHUNKS_BIOMES => Ok(P::CChunksBiomes(structured::biomes_read(r)?)),
        ids::COMMAND_SUGGESTIONS => Ok(P::CCommandSuggestions(structured::suggestions_read(r)?)),
        ids::COMMANDS => Ok(P::CCommands(structured::commands_read(r)?)),
        ids::CUSTOM_CHAT_COMPLETIONS => {
            Ok(P::CCustomChatCompletions(structured::completions_read(r)?))
        }
        ids::CUSTOM_REPORT_DETAILS => Ok(P::CPlayCustomReportDetails(structured::details_read(r)?)),
        ids::DAMAGE_EVENT => Ok(P::CDamageEvent(structured::damage_read(r)?)),
        ids::DEBUG_BLOCK_VALUE => Ok(P::CDebugBlockValue(structured::debug_block_read(r)?)),
        ids::DEBUG_CHUNK_VALUE => Ok(P::CDebugChunkValue(structured::debug_chunk_read(r)?)),
        ids::DEBUG_ENTITY_VALUE => Ok(P::CDebugEntityValue(structured::debug_entity_read(r)?)),
        ids::DEBUG_EVENT => Ok(P::CDebugEvent(structured::debug_event_read(r)?)),
        ids::DEBUG_SAMPLE => Ok(P::CDebugSample(structured::debug_sample_read(r)?)),
        ids::SET_ENTITY_DATA => Ok(P::CSetEntityMetadata(structured::metadata_read(r)?)),
        ids::SOUND_ENTITY => Ok(P::CEntitySoundEffect(structured::entity_sound_read(r)?)),
        ids::EXPLODE => Ok(P::CExplosion(structured::explosion_read(r)?)),
        ids::GAME_TEST_HIGHLIGHT_POS => {
            Ok(P::CGameTestHighlightPos(structured::highlight_read(r)?))
        }
        ids::LIGHT_UPDATE => Ok(P::CLightUpdate(structured::light_read(r)?)),
        ids::LOGIN => Ok(P::CLogin(structured::login_read(r)?)),
        ids::MAP_ITEM_DATA => Ok(P::CMapItemData(structured::map_read(r)?)),
        ids::MERCHANT_OFFERS => Ok(P::CMerchantOffers(structured::merchant_read(r)?)),
        ids::MOVE_MINECART_ALONG_TRACK => {
            Ok(P::CMoveMinecartAlongTrack(structured::minecart_read(r)?))
        }
        ids::SECTION_BLOCKS_UPDATE => Ok(P::CMultiBlockUpdate(structured::multi_block_read(r)?)),
        ids::LEVEL_PARTICLES => Ok(P::CParticle(structured::particle_read(r)?)),
        ids::PLACE_GHOST_RECIPE => Ok(P::CPlaceGhostRecipe(structured::ghost_read(r)?)),
        ids::PLAYER_CHAT => Ok(P::CPlayerChatMessage(structured::chat_read(r)?)),
        ids::PLAYER_INFO_UPDATE => Ok(P::CPlayerInfoUpdate(structured::player_info_read(r)?)),
        ids::SERVER_DATA => Ok(P::CServerData(structured::server_data_read(r)?)),
        ids::SERVER_LINKS => Ok(P::CPlayServerLinks(structured::links_read(r)?)),
        ids::SET_EQUIPMENT => Ok(P::CSetEquipment(structured::equipment_read(r)?)),
        ids::SET_PLAYER_TEAM => Ok(P::CSetPlayerTeam(structured::team_read(r)?)),
        ids::SET_TIME => Ok(P::CUpdateTime(structured::time_read(r)?)),
        ids::SHOW_DIALOG => Ok(P::CPlayShowDialog(structured::dialog_read(r)?)),
        ids::SOUND => Ok(P::CSoundEffect(structured::sound_read(r)?)),
        ids::STOP_SOUND => Ok(P::CStopSound(structured::stop_sound_read(r)?)),
        ids::TEST_INSTANCE_BLOCK_STATUS => Ok(P::CTestInstanceBlockStatus(
            structured::test_status_read(r)?,
        )),
        ids::FORGET_LEVEL_CHUNK => Ok(P::CUnloadChunk(structured::unload_read(r)?)),
        ids::UPDATE_ADVANCEMENTS => Ok(P::CUpdateAdvancements(structured::advancements_read(r)?)),
        ids::UPDATE_ATTRIBUTES => Ok(P::CUpdateAttributes(structured::attributes_read(r)?)),
        ids::MOVE_ENTITY_POS => Ok(P::CUpdateEntityPos(structured::move_pos_read(r)?)),
        ids::MOVE_ENTITY_POS_ROT => Ok(P::CUpdateEntityPosRot(structured::move_pos_rot_read(r)?)),
        ids::SET_OBJECTIVE => Ok(P::CUpdateObjectives(structured::objective_read(r)?)),
        ids::SET_SCORE => Ok(P::CUpdateScore(structured::score_read(r)?)),
        ids::WAYPOINT => Ok(P::CWaypoint(structured::waypoint_read(r)?)),
        _ => Err("unrecognized Play packet ID".to_owned()),
    }
}

#[cfg(test)]
const PLAY_CASES: &[&str] = &[
    "c-acknowledge-block-change",
    "c-action-bar",
    "c-set-block-destroy-stage",
    "c-block-entity-data",
    "c-block-event",
    "c-block-update",
    "c-center-chunk",
    "c-change-difficulty",
    "c-chunk-batch-end",
    "c-clear-title",
    "c-close-container",
    "c-combat-death",
    "c-combat-end",
    "c-play-cookie-request",
    "c-custom-payload",
    "c-delete-chat",
    "c-play-disconnect",
    "c-disguised-chat-message",
    "c-display-objective",
    "c-entity-animation",
    "c-entity-status",
    "c-entity-velocity",
    "c-game-event",
    "c-game-rule-values",
    "c-head-rot",
    "c-hurt-animation",
    "c-initialize-world-border",
    "c-item-cooldown",
    "c-keep-alive",
    "c-level-event",
    "c-move-vehicle",
    "c-open-book",
    "c-open-mount-screen",
    "c-open-screen",
    "c-open-sign-editor",
    "c-play-ping",
    "c-ping-response",
    "c-player-abilities",
    "c-player-look-at",
    "c-player-position",
    "c-remove-player-info",
    "c-player-rotation",
    "c-player-spawn-position",
    "c-post-effects",
    "c-projectile-power",
    "c-recipe-book-add",
    "c-recipe-book-remove",
    "c-recipe-book-settings",
    "c-remove-entities",
    "c-remove-mob-effect",
    "c-remove-resource-pack",
    "c-reset-score",
    "c-respawn",
    "c-select-advancements-tab",
    "c-set-border-center",
    "c-set-border-lerp-size",
    "c-set-border-size",
    "c-set-border-warning-delay",
    "c-set-border-warning-distance",
    "c-set-camera",
    "c-set-chunk-cache-radius",
    "c-set-container-content",
    "c-set-container-property",
    "c-set-container-slot",
    "c-set-cursor-item",
    "c-set-entity-link",
    "c-set-experience",
    "c-set-health",
    "c-set-passengers",
    "c-set-player-inventory",
    "c-set-simulation-distance",
    "c-title-text",
    "c-title-animation",
    "c-spawn-entity",
    "c-store-cookie",
    "c-subtitle",
    "c-tab-list",
    "c-tag-query-response",
    "c-take-item-entity",
    "c-teleport-entity",
    "c-ticking-state",
    "c-ticking-step",
    "c-transfer",
    "c-update-entity-rot",
    "c-update-mob-effect",
    "c-update-recipes",
    "c-world-event",
    "c-bundle-delimiter",
    "c-chunk-batch-start",
    "c-play-clear-dialog",
    "c-combat-enter",
    "c-low-disk-space-warning",
    "c-start-configuration",
    "c-add-resource-pack",
    "c-award-stats",
    "c-boss-event",
    "c-chunks-biomes",
    "c-command-suggestions",
    "c-commands",
    "c-custom-chat-completions",
    "c-play-custom-report-details",
    "c-damage-event",
    "c-debug-block-value",
    "c-debug-chunk-value",
    "c-debug-entity-value",
    "c-debug-event",
    "c-debug-sample",
    "c-set-entity-metadata",
    "c-entity-sound-effect",
    "c-explosion",
    "c-game-test-highlight-pos",
    "c-light-update",
    "c-login",
    "c-map-item-data",
    "c-merchant-offers",
    "c-move-minecart-along-track",
    "c-multi-block-update",
    "c-particle",
    "c-place-ghost-recipe",
    "c-player-chat-message",
    "c-player-info-update",
    "c-server-data",
    "c-play-server-links",
    "c-set-equipment",
    "c-set-player-team",
    "c-update-time",
    "c-play-show-dialog",
    "c-sound-effect",
    "c-stop-sound",
    "c-test-instance-block-status",
    "c-unload-chunk",
    "c-update-advancements",
    "c-update-attributes",
    "c-update-entity-pos",
    "c-update-entity-pos-rot",
    "c-update-objectives",
    "c-update-score",
    "c-waypoint",
];
