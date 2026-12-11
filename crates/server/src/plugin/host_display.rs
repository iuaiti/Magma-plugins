use wasmtime::component::{HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::{
    display::{
        self, BillboardMode, BlockDisplayEntity, DisplayEntity, DisplayTransformation, Host,
        HostBlockDisplayEntity, HostDisplayEntity, HostInteractionEntity, HostItemDisplayEntity,
        HostTextDisplayEntity, InteractionEntity, ItemDisplayEntity, ItemDisplayMode, Quaternionf,
        TextAlignment, TextDisplayEntity, Vector3f,
    },
    item_stack::ItemStack,
    text::TextComponent,
    uuid::Uuid,
    world::Entity,
};
use crate::plugin::bridge::{
    DisplayEntitySnapshot, DisplayMutation, DisplayTransformWire, HostQuery, HostReply,
};
use crate::plugin::host_entity::handle_to_target;
use crate::plugin::host_server::wit_from_u128;
use crate::plugin::host_text::PluginText;
use crate::plugin::host_world::unexpected_reply;
use crate::plugin::state::PluginState;

pub(crate) fn register_display(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    display::add_to_linker::<_, HasSelf<_>>(linker, |state| state)
}

impl Host for PluginState {}

fn billboard_from_u8(v: u8) -> BillboardMode {
    match v {
        1 => BillboardMode::Vertical,
        2 => BillboardMode::Horizontal,
        3 => BillboardMode::Center,
        _ => BillboardMode::Fixed,
    }
}

fn billboard_to_u8(mode: BillboardMode) -> u8 {
    match mode {
        BillboardMode::Fixed => 0,
        BillboardMode::Vertical => 1,
        BillboardMode::Horizontal => 2,
        BillboardMode::Center => 3,
    }
}

fn item_mode_from_u8(v: u8) -> ItemDisplayMode {
    match v {
        1 => ItemDisplayMode::ThirdpersonLefthand,
        2 => ItemDisplayMode::ThirdpersonRighthand,
        3 => ItemDisplayMode::FirstpersonLefthand,
        4 => ItemDisplayMode::FirstpersonRighthand,
        5 => ItemDisplayMode::Head,
        6 => ItemDisplayMode::Gui,
        7 => ItemDisplayMode::Ground,
        8 => ItemDisplayMode::Fixed,
        _ => ItemDisplayMode::None,
    }
}

fn item_mode_to_u8(mode: ItemDisplayMode) -> u8 {
    match mode {
        ItemDisplayMode::None => 0,
        ItemDisplayMode::ThirdpersonLefthand => 1,
        ItemDisplayMode::ThirdpersonRighthand => 2,
        ItemDisplayMode::FirstpersonLefthand => 3,
        ItemDisplayMode::FirstpersonRighthand => 4,
        ItemDisplayMode::Head => 5,
        ItemDisplayMode::Gui => 6,
        ItemDisplayMode::Ground => 7,
        ItemDisplayMode::Fixed => 8,
    }
}

fn text_align_from_u8(v: u8) -> TextAlignment {
    match v {
        1 => TextAlignment::Left,
        2 => TextAlignment::Right,
        _ => TextAlignment::Center,
    }
}

fn text_align_to_u8(align: TextAlignment) -> u8 {
    match align {
        TextAlignment::Center => 0,
        TextAlignment::Left => 1,
        TextAlignment::Right => 2,
    }
}

fn require_display_snap(
    state: &PluginState,
    method: &str,
    rep: u32,
) -> wasmtime::Result<DisplayEntitySnapshot> {
    let handle = state.get_display_handle(rep)?;
    let target = handle_to_target(handle);
    match state.require_live(method, HostQuery::GetDisplayEntity(target))? {
        HostReply::DisplayEntity(Some(snap)) => Ok(*snap),
        HostReply::DisplayEntity(None) => Err(wasmtime::format_err!(
            "{method}: target is no longer a display entity"
        )),
        other => Err(unexpected_reply(method, other)),
    }
}

fn mutate_display(
    state: &PluginState,
    method: &str,
    rep: u32,
    mutation: DisplayMutation,
) -> wasmtime::Result<()> {
    let handle = state.get_display_handle(rep)?;
    let target = handle_to_target(handle);
    state.require_unit(
        method,
        HostQuery::MutateDisplayEntity {
            target,
            mutation: Box::new(mutation),
        },
    )
}

fn from_entity_matching(
    state: &mut PluginState,
    method: &str,
    entity: Resource<Entity>,
    predicate: impl FnOnce(&str) -> bool,
) -> wasmtime::Result<Option<u32>> {
    let handle = PluginState::get_entity(state, &entity)?.clone();
    if !predicate(handle.entity_type()) {
        return Ok(None);
    }
    let target = handle_to_target(&handle);
    match state.require_live(method, HostQuery::GetDisplayEntity(target))? {
        HostReply::DisplayEntity(Some(_)) => Ok(Some(state.insert_display_handle(handle))),
        HostReply::DisplayEntity(None) => Ok(None),
        other => Err(unexpected_reply(method, other)),
    }
}

fn is_display_type(ty: &str) -> bool {
    matches!(
        ty,
        "minecraft:block_display" | "minecraft:item_display" | "minecraft:text_display"
    )
}

impl HostDisplayEntity for PluginState {
    fn from_entity(
        &mut self,
        entity: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<DisplayEntity>>> {
        Ok(
            from_entity_matching(self, "display-entity.from-entity", entity, is_display_type)?
                .map(Resource::new_own),
        )
    }

    fn get_entity(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<Resource<Entity>> {
        let handle = self.get_display_handle(self_.rep())?.clone();
        Ok(self.push_entity(handle))
    }

    fn get_transformation(
        &mut self,
        self_: Resource<DisplayEntity>,
    ) -> wasmtime::Result<DisplayTransformation> {
        let tr =
            require_display_snap(self, "display-entity.get-transformation", self_.rep())?.transform;
        Ok(DisplayTransformation {
            translation: Vector3f {
                x: tr.translation[0],
                y: tr.translation[1],
                z: tr.translation[2],
            },
            scale: Vector3f {
                x: tr.scale[0],
                y: tr.scale[1],
                z: tr.scale[2],
            },
            left_rotation: Quaternionf {
                x: tr.left_rotation[0],
                y: tr.left_rotation[1],
                z: tr.left_rotation[2],
                w: tr.left_rotation[3],
            },
            right_rotation: Quaternionf {
                x: tr.right_rotation[0],
                y: tr.right_rotation[1],
                z: tr.right_rotation[2],
                w: tr.right_rotation[3],
            },
        })
    }

    fn set_transformation(
        &mut self,
        self_: Resource<DisplayEntity>,
        transformation: DisplayTransformation,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-transformation",
            self_.rep(),
            DisplayMutation::Transformation(DisplayTransformWire {
                translation: [
                    transformation.translation.x,
                    transformation.translation.y,
                    transformation.translation.z,
                ],
                scale: [
                    transformation.scale.x,
                    transformation.scale.y,
                    transformation.scale.z,
                ],
                left_rotation: [
                    transformation.left_rotation.x,
                    transformation.left_rotation.y,
                    transformation.left_rotation.z,
                    transformation.left_rotation.w,
                ],
                right_rotation: [
                    transformation.right_rotation.x,
                    transformation.right_rotation.y,
                    transformation.right_rotation.z,
                    transformation.right_rotation.w,
                ],
            }),
        )
    }

    fn get_interpolation_duration(
        &mut self,
        self_: Resource<DisplayEntity>,
    ) -> wasmtime::Result<i32> {
        Ok(require_display_snap(
            self,
            "display-entity.get-interpolation-duration",
            self_.rep(),
        )?
        .interpolation_duration)
    }

    fn set_interpolation_duration(
        &mut self,
        self_: Resource<DisplayEntity>,
        duration: i32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-interpolation-duration",
            self_.rep(),
            DisplayMutation::InterpolationDuration(duration),
        )
    }

    fn get_interpolation_start(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_display_snap(self, "display-entity.get-interpolation-start", self_.rep())?
                .interpolation_start,
        )
    }

    fn set_interpolation_start(
        &mut self,
        self_: Resource<DisplayEntity>,
        delta_ticks: i32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-interpolation-start",
            self_.rep(),
            DisplayMutation::InterpolationStart(delta_ticks),
        )
    }

    fn get_teleport_duration(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_display_snap(self, "display-entity.get-teleport-duration", self_.rep())?
                .teleport_duration,
        )
    }

    fn set_teleport_duration(
        &mut self,
        self_: Resource<DisplayEntity>,
        duration: i32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-teleport-duration",
            self_.rep(),
            DisplayMutation::TeleportDuration(duration),
        )
    }

    fn get_billboard(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<BillboardMode> {
        Ok(billboard_from_u8(
            require_display_snap(self, "display-entity.get-billboard", self_.rep())?.billboard,
        ))
    }

    fn set_billboard(
        &mut self,
        self_: Resource<DisplayEntity>,
        mode: BillboardMode,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-billboard",
            self_.rep(),
            DisplayMutation::Billboard(billboard_to_u8(mode)),
        )
    }

    fn get_view_range(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<f32> {
        Ok(require_display_snap(self, "display-entity.get-view-range", self_.rep())?.view_range)
    }

    fn set_view_range(
        &mut self,
        self_: Resource<DisplayEntity>,
        range: f32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-view-range",
            self_.rep(),
            DisplayMutation::ViewRange(range),
        )
    }

    fn get_shadow_radius(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<f32> {
        Ok(
            require_display_snap(self, "display-entity.get-shadow-radius", self_.rep())?
                .shadow_radius,
        )
    }

    fn set_shadow_radius(
        &mut self,
        self_: Resource<DisplayEntity>,
        radius: f32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-shadow-radius",
            self_.rep(),
            DisplayMutation::ShadowRadius(radius),
        )
    }

    fn get_shadow_strength(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<f32> {
        Ok(
            require_display_snap(self, "display-entity.get-shadow-strength", self_.rep())?
                .shadow_strength,
        )
    }

    fn set_shadow_strength(
        &mut self,
        self_: Resource<DisplayEntity>,
        strength: f32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-shadow-strength",
            self_.rep(),
            DisplayMutation::ShadowStrength(strength),
        )
    }

    fn get_display_width(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<f32> {
        Ok(
            require_display_snap(self, "display-entity.get-display-width", self_.rep())?
                .display_width,
        )
    }

    fn set_display_width(
        &mut self,
        self_: Resource<DisplayEntity>,
        width: f32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-display-width",
            self_.rep(),
            DisplayMutation::DisplayWidth(width),
        )
    }

    fn get_display_height(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<f32> {
        Ok(
            require_display_snap(self, "display-entity.get-display-height", self_.rep())?
                .display_height,
        )
    }

    fn set_display_height(
        &mut self,
        self_: Resource<DisplayEntity>,
        height: f32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-display-height",
            self_.rep(),
            DisplayMutation::DisplayHeight(height),
        )
    }

    fn get_glow_color_override(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_display_snap(self, "display-entity.get-glow-color-override", self_.rep())?
                .glow_color_override,
        )
    }

    fn set_glow_color_override(
        &mut self,
        self_: Resource<DisplayEntity>,
        color: i32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-glow-color-override",
            self_.rep(),
            DisplayMutation::GlowColorOverride(color),
        )
    }

    fn get_brightness(&mut self, self_: Resource<DisplayEntity>) -> wasmtime::Result<i32> {
        Ok(require_display_snap(self, "display-entity.get-brightness", self_.rep())?.brightness)
    }

    fn set_brightness(
        &mut self,
        self_: Resource<DisplayEntity>,
        brightness: i32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "display-entity.set-brightness",
            self_.rep(),
            DisplayMutation::Brightness(brightness),
        )
    }

    fn drop(&mut self, rep: Resource<DisplayEntity>) -> wasmtime::Result<()> {
        self.remove_display_handle(rep.rep());
        Ok(())
    }
}

impl HostBlockDisplayEntity for PluginState {
    fn from_entity(
        &mut self,
        entity: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<BlockDisplayEntity>>> {
        Ok(
            from_entity_matching(self, "block-display-entity.from-entity", entity, |ty| {
                ty == "minecraft:block_display"
            })?
            .map(Resource::new_own),
        )
    }

    fn get_display(
        &mut self,
        self_: Resource<BlockDisplayEntity>,
    ) -> wasmtime::Result<Resource<DisplayEntity>> {
        let h = self.get_display_handle(self_.rep())?.clone();
        Ok(Resource::new_own(self.insert_display_handle(h)))
    }

    fn get_entity(
        &mut self,
        self_: Resource<BlockDisplayEntity>,
    ) -> wasmtime::Result<Resource<Entity>> {
        let h = self.get_display_handle(self_.rep())?.clone();
        Ok(self.push_entity(h))
    }

    fn get_block_state_id(&mut self, self_: Resource<BlockDisplayEntity>) -> wasmtime::Result<u16> {
        Ok(
            require_display_snap(self, "block-display-entity.get-block-state-id", self_.rep())?
                .block_state_id,
        )
    }

    fn set_block_state_id(
        &mut self,
        self_: Resource<BlockDisplayEntity>,
        state_id: u16,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "block-display-entity.set-block-state-id",
            self_.rep(),
            DisplayMutation::BlockStateId(state_id),
        )
    }

    fn drop(&mut self, rep: Resource<BlockDisplayEntity>) -> wasmtime::Result<()> {
        self.remove_display_handle(rep.rep());
        Ok(())
    }
}

impl HostItemDisplayEntity for PluginState {
    fn from_entity(
        &mut self,
        entity: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<ItemDisplayEntity>>> {
        Ok(
            from_entity_matching(self, "item-display-entity.from-entity", entity, |ty| {
                ty == "minecraft:item_display"
            })?
            .map(Resource::new_own),
        )
    }

    fn get_display(
        &mut self,
        self_: Resource<ItemDisplayEntity>,
    ) -> wasmtime::Result<Resource<DisplayEntity>> {
        let h = self.get_display_handle(self_.rep())?.clone();
        Ok(Resource::new_own(self.insert_display_handle(h)))
    }

    fn get_entity(
        &mut self,
        self_: Resource<ItemDisplayEntity>,
    ) -> wasmtime::Result<Resource<Entity>> {
        let h = self.get_display_handle(self_.rep())?.clone();
        Ok(self.push_entity(h))
    }

    fn get_item(
        &mut self,
        self_: Resource<ItemDisplayEntity>,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        let item = require_display_snap(self, "item-display-entity.get-item", self_.rep())?.item;
        Ok(item.map(|stack| self.push_item_stack(*stack)))
    }

    fn set_item(
        &mut self,
        self_: Resource<ItemDisplayEntity>,
        item: Option<Resource<ItemStack>>,
    ) -> wasmtime::Result<()> {
        let stack = match item {
            Some(res) => Some(Box::new(self.take_item_stack(res)?)),
            None => None,
        };
        mutate_display(
            self,
            "item-display-entity.set-item",
            self_.rep(),
            DisplayMutation::Item(stack),
        )
    }

    fn get_item_display_mode(
        &mut self,
        self_: Resource<ItemDisplayEntity>,
    ) -> wasmtime::Result<ItemDisplayMode> {
        Ok(item_mode_from_u8(
            require_display_snap(
                self,
                "item-display-entity.get-item-display-mode",
                self_.rep(),
            )?
            .item_display_mode,
        ))
    }

    fn set_item_display_mode(
        &mut self,
        self_: Resource<ItemDisplayEntity>,
        mode: ItemDisplayMode,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "item-display-entity.set-item-display-mode",
            self_.rep(),
            DisplayMutation::ItemDisplayMode(item_mode_to_u8(mode)),
        )
    }

    fn drop(&mut self, rep: Resource<ItemDisplayEntity>) -> wasmtime::Result<()> {
        self.remove_display_handle(rep.rep());
        Ok(())
    }
}

impl HostTextDisplayEntity for PluginState {
    fn from_entity(
        &mut self,
        entity: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<TextDisplayEntity>>> {
        Ok(
            from_entity_matching(self, "text-display-entity.from-entity", entity, |ty| {
                ty == "minecraft:text_display"
            })?
            .map(Resource::new_own),
        )
    }

    fn get_display(
        &mut self,
        self_: Resource<TextDisplayEntity>,
    ) -> wasmtime::Result<Resource<DisplayEntity>> {
        let h = self.get_display_handle(self_.rep())?.clone();
        Ok(Resource::new_own(self.insert_display_handle(h)))
    }

    fn get_entity(
        &mut self,
        self_: Resource<TextDisplayEntity>,
    ) -> wasmtime::Result<Resource<Entity>> {
        let h = self.get_display_handle(self_.rep())?.clone();
        Ok(self.push_entity(h))
    }

    fn get_text(
        &mut self,
        self_: Resource<TextDisplayEntity>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        let tag = require_display_snap(self, "text-display-entity.get-text", self_.rep())?.text;
        Ok(self.push_text(PluginText::from_nbt_tag(tag)))
    }

    fn set_text(
        &mut self,
        self_: Resource<TextDisplayEntity>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let tag = self.take_text(text)?.to_nbt();
        mutate_display(
            self,
            "text-display-entity.set-text",
            self_.rep(),
            DisplayMutation::Text(tag),
        )
    }

    fn get_line_width(&mut self, self_: Resource<TextDisplayEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_display_snap(self, "text-display-entity.get-line-width", self_.rep())?
                .line_width,
        )
    }

    fn set_line_width(
        &mut self,
        self_: Resource<TextDisplayEntity>,
        width: i32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "text-display-entity.set-line-width",
            self_.rep(),
            DisplayMutation::LineWidth(width),
        )
    }

    fn get_background(&mut self, self_: Resource<TextDisplayEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_display_snap(self, "text-display-entity.get-background", self_.rep())?
                .background,
        )
    }

    fn set_background(
        &mut self,
        self_: Resource<TextDisplayEntity>,
        color: i32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "text-display-entity.set-background",
            self_.rep(),
            DisplayMutation::Background(color),
        )
    }

    fn get_text_opacity(&mut self, self_: Resource<TextDisplayEntity>) -> wasmtime::Result<i8> {
        Ok(
            require_display_snap(self, "text-display-entity.get-text-opacity", self_.rep())?
                .text_opacity,
        )
    }

    fn set_text_opacity(
        &mut self,
        self_: Resource<TextDisplayEntity>,
        opacity: i8,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "text-display-entity.set-text-opacity",
            self_.rep(),
            DisplayMutation::TextOpacity(opacity),
        )
    }

    fn get_shadow(&mut self, self_: Resource<TextDisplayEntity>) -> wasmtime::Result<bool> {
        Ok(require_display_snap(self, "text-display-entity.get-shadow", self_.rep())?.shadow)
    }

    fn set_shadow(
        &mut self,
        self_: Resource<TextDisplayEntity>,
        shadow: bool,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "text-display-entity.set-shadow",
            self_.rep(),
            DisplayMutation::Shadow(shadow),
        )
    }

    fn get_see_through(&mut self, self_: Resource<TextDisplayEntity>) -> wasmtime::Result<bool> {
        Ok(
            require_display_snap(self, "text-display-entity.get-see-through", self_.rep())?
                .see_through,
        )
    }

    fn set_see_through(
        &mut self,
        self_: Resource<TextDisplayEntity>,
        see_through: bool,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "text-display-entity.set-see-through",
            self_.rep(),
            DisplayMutation::SeeThrough(see_through),
        )
    }

    fn get_default_background(
        &mut self,
        self_: Resource<TextDisplayEntity>,
    ) -> wasmtime::Result<bool> {
        Ok(require_display_snap(
            self,
            "text-display-entity.get-default-background",
            self_.rep(),
        )?
        .default_background)
    }

    fn set_default_background(
        &mut self,
        self_: Resource<TextDisplayEntity>,
        default_background: bool,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "text-display-entity.set-default-background",
            self_.rep(),
            DisplayMutation::DefaultBackground(default_background),
        )
    }

    fn get_alignment(
        &mut self,
        self_: Resource<TextDisplayEntity>,
    ) -> wasmtime::Result<TextAlignment> {
        Ok(text_align_from_u8(
            require_display_snap(self, "text-display-entity.get-alignment", self_.rep())?.alignment,
        ))
    }

    fn set_alignment(
        &mut self,
        self_: Resource<TextDisplayEntity>,
        alignment: TextAlignment,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "text-display-entity.set-alignment",
            self_.rep(),
            DisplayMutation::Alignment(text_align_to_u8(alignment)),
        )
    }

    fn drop(&mut self, rep: Resource<TextDisplayEntity>) -> wasmtime::Result<()> {
        self.remove_display_handle(rep.rep());
        Ok(())
    }
}

impl HostInteractionEntity for PluginState {
    fn from_entity(
        &mut self,
        entity: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<InteractionEntity>>> {
        Ok(
            from_entity_matching(self, "interaction-entity.from-entity", entity, |ty| {
                ty == "minecraft:interaction"
            })?
            .map(Resource::new_own),
        )
    }

    fn get_entity(
        &mut self,
        self_: Resource<InteractionEntity>,
    ) -> wasmtime::Result<Resource<Entity>> {
        let h = self.get_display_handle(self_.rep())?.clone();
        Ok(self.push_entity(h))
    }

    fn get_width(&mut self, self_: Resource<InteractionEntity>) -> wasmtime::Result<f32> {
        Ok(
            require_display_snap(self, "interaction-entity.get-width", self_.rep())?
                .interaction_width,
        )
    }

    fn set_width(
        &mut self,
        self_: Resource<InteractionEntity>,
        width: f32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "interaction-entity.set-width",
            self_.rep(),
            DisplayMutation::InteractionWidth(width),
        )
    }

    fn get_height(&mut self, self_: Resource<InteractionEntity>) -> wasmtime::Result<f32> {
        Ok(
            require_display_snap(self, "interaction-entity.get-height", self_.rep())?
                .interaction_height,
        )
    }

    fn set_height(
        &mut self,
        self_: Resource<InteractionEntity>,
        height: f32,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "interaction-entity.set-height",
            self_.rep(),
            DisplayMutation::InteractionHeight(height),
        )
    }

    fn get_response(&mut self, self_: Resource<InteractionEntity>) -> wasmtime::Result<bool> {
        Ok(
            require_display_snap(self, "interaction-entity.get-response", self_.rep())?
                .interaction_response,
        )
    }

    fn set_response(
        &mut self,
        self_: Resource<InteractionEntity>,
        response: bool,
    ) -> wasmtime::Result<()> {
        mutate_display(
            self,
            "interaction-entity.set-response",
            self_.rep(),
            DisplayMutation::InteractionResponse(response),
        )
    }

    fn get_last_attacker(
        &mut self,
        self_: Resource<InteractionEntity>,
    ) -> wasmtime::Result<Option<Uuid>> {
        Ok(
            require_display_snap(self, "interaction-entity.get-last-attacker", self_.rep())?
                .last_attacker
                .map(wit_from_u128),
        )
    }

    fn get_last_interaction(
        &mut self,
        self_: Resource<InteractionEntity>,
    ) -> wasmtime::Result<Option<Uuid>> {
        Ok(
            require_display_snap(self, "interaction-entity.get-last-interaction", self_.rep())?
                .last_interaction
                .map(wit_from_u128),
        )
    }

    fn drop(&mut self, rep: Resource<InteractionEntity>) -> wasmtime::Result<()> {
        self.remove_display_handle(rep.rep());
        Ok(())
    }
}
