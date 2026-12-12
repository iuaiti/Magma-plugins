#![forbid(unsafe_code)]
#![deny(clippy::all)]

use super::*;

// Packet-reachable definitions from the frozen java-packets WIT and its UUID dependency.
packet_schema! {
    records {
        ConfigSClientInformationConfig {
            locale: String => "locale",
            view_distance: u8 => "view-distance",
            chat_mode: i32 => "chat-mode",
            chat_colors: bool => "chat-colors",
            skin_parts: u8 => "skin-parts",
            main_hand: i32 => "main-hand",
            text_filtering: bool => "text-filtering",
            server_listing: bool => "server-listing",
        }
        ConfigSConfigCookieResponse {
            key: String => "key",
            has_payload: bool => "has-payload",
            payload: Option<Vec<u8>> => "payload",
        }
        ConfigSCustomClickAction {
            action_id: String => "action-id",
            payload: Option<Vec<u8>> => "payload",
        }
        ConfigSKeepAlive {
            keep_alive_id: i64 => "keep-alive-id",
        }
        ConfigSKnownPacks {
            known_packs: Vec<String> => "known-packs",
        }
        ConfigSPluginMessage {
            channel: String => "channel",
            data: Vec<u8> => "data",
        }
        ConfigSConfigPong {
            id: i32 => "id",
        }
        ConfigSConfigResourcePack {
            uuid: Uuid => "uuid",
            result: i32 => "result",
        }
        LoginSLoginCookieResponse {
            key: String => "key",
            payload: Option<Vec<u8>> => "payload",
        }
        LoginSLoginStart {
            name: String => "name",
            uuid: Uuid => "uuid",
        }
        LoginSLoginPluginResponse {
            message_id: i32 => "message-id",
            data: Option<Vec<u8>> => "data",
        }
        SAttack {
            entity_id: i32 => "entity-id",
        }
        SBlockEntityTagQuery {
            transaction_id: i32 => "transaction-id",
            location: (i32, i32, i32) => "location",
        }
        SBundleItemSelected {
            slot_id: i32 => "slot-id",
            selected_item_index: i32 => "selected-item-index",
        }
        SChangeDifficulty {
            difficulty: String => "difficulty",
        }
        SChangeGameMode {
            game_mode: String => "game-mode",
        }
        SChatAck {
            offset: i32 => "offset",
        }
        SChatCommand {
            command: String => "command",
        }
        ArgumentSignature {
            name: String => "name",
            signature: Vec<u8> => "signature",
        }
        SChatCommandSigned {
            command: String => "command",
            timestamp: i64 => "timestamp",
            salt: i64 => "salt",
            argument_signatures: Vec<ArgumentSignature> => "argument-signatures",
            message_count: i32 => "message-count",
            acknowledged: Vec<u8> => "acknowledged",
            checksum: u8 => "checksum",
        }
        SChatMessage {
            message: String => "message",
            timestamp: i64 => "timestamp",
            salt: i64 => "salt",
            signature: Option<Vec<u8>> => "signature",
            message_count: i32 => "message-count",
            acknowledged: Vec<u8> => "acknowledged",
            checksum: u8 => "checksum",
        }
        SChunkBatch {
            chunks_per_tick: f32 => "chunks-per-tick",
        }
        SClickSlot {
            sync_id: i32 => "sync-id",
            revision: i32 => "revision",
            slot: i32 => "slot",
            button: u8 => "button",
            mode: SlotActionType => "mode",
            length_of_array: i32 => "length-of-array",
            array_of_changed_slots: Vec<(i32, String)> => "array-of-changed-slots",
            carried_item: String => "carried-item",
        }
        SClientCommand {
            action_id: i32 => "action-id",
        }
        SClientInformationPlay {
            locale: String => "locale",
            view_distance: u8 => "view-distance",
            chat_mode: i32 => "chat-mode",
            chat_colors: bool => "chat-colors",
            skin_parts: u8 => "skin-parts",
            main_hand: i32 => "main-hand",
            text_filtering: bool => "text-filtering",
            server_listing: bool => "server-listing",
        }
        SCloseContainer {
            window_id: i32 => "window-id",
        }
        SCommandSuggestion {
            id: i32 => "id",
            command: String => "command",
        }
        SContainerButtonClick {
            window_id: i32 => "window-id",
            button_id: i32 => "button-id",
        }
        SContainerSlotStateChanged {
            slot_id: i32 => "slot-id",
            container_id: i32 => "container-id",
            new_state: bool => "new-state",
        }
        SCookieResponse {
            key: String => "key",
            payload: Option<Vec<u8>> => "payload",
        }
        SCustomClickAction {
            action_id: String => "action-id",
            payload: Option<Vec<u8>> => "payload",
        }
        SCustomPayload {
            channel: String => "channel",
            data: Vec<u8> => "data",
        }
        SDebugSampleSubscription {
            sample_type: i32 => "sample-type",
        }
        SDebugSubscriptionRequest {
            sample_type: i32 => "sample-type",
        }
        SEditBook {
            slot: i32 => "slot",
            pages: Vec<String> => "pages",
            title: Option<String> => "title",
        }
        SEntityTagQuery {
            transaction_id: i32 => "transaction-id",
            entity_id: i32 => "entity-id",
        }
        SInteract {
            entity_id: i32 => "entity-id",
            r_type: i32 => "r-type",
            target_position: Option<(f64, f64, f64)> => "target-position",
            hand: Option<i32> => "hand",
            sneaking: bool => "sneaking",
        }
        SJigsawGenerate {
            pos: (i32, i32, i32) => "pos",
            levels: i32 => "levels",
            keep_jigsaws: bool => "keep-jigsaws",
        }
        SKeepAlive {
            keep_alive_id: i64 => "keep-alive-id",
        }
        SLockDifficulty {
            locked: bool => "locked",
        }
        SMoveVehicle {
            x: f64 => "x",
            y: f64 => "y",
            z: f64 => "z",
            yaw: f32 => "yaw",
            pitch: f32 => "pitch",
            on_ground: bool => "on-ground",
        }
        SPaddleBoat {
            left_paddle: bool => "left-paddle",
            right_paddle: bool => "right-paddle",
        }
        SPickItemFromBlock {
            pos: (i32, i32, i32) => "pos",
            include_data: bool => "include-data",
        }
        SPickItemFromEntity {
            id: i32 => "id",
            include_data: bool => "include-data",
        }
        SPlayPingRequest {
            payload: i64 => "payload",
        }
        SPlaceRecipe {
            container_id: u8 => "container-id",
            recipe_display_id: i32 => "recipe-display-id",
            use_max_items: bool => "use-max-items",
        }
        SPlayerAbilities {
            flags: u8 => "flags",
            fly_speed: Option<f32> => "fly-speed",
            walk_speed: Option<f32> => "walk-speed",
        }
        SPlayerAction {
            status: i32 => "status",
            position: (i32, i32, i32) => "position",
            face: u8 => "face",
            sequence: i32 => "sequence",
        }
        SPlayerCommand {
            entity_id: i32 => "entity-id",
            action: Action => "action",
            jump_boost: i32 => "jump-boost",
        }
        SSetPlayerGround {
            on_ground: bool => "on-ground",
        }
        SPlayerInput {
            input: u8 => "input",
        }
        SPlayerPosition {
            position: (f64, f64, f64) => "position",
            collision: u8 => "collision",
        }
        SPlayerPositionRotation {
            position: (f64, f64, f64) => "position",
            yaw: f32 => "yaw",
            pitch: f32 => "pitch",
            collision: u8 => "collision",
        }
        SPlayerRotation {
            yaw: f32 => "yaw",
            pitch: f32 => "pitch",
            ground: bool => "ground",
        }
        SPlayerSession {
            session_id: Uuid => "session-id",
            expires_at: i64 => "expires-at",
            public_key: Vec<u8> => "public-key",
            key_signature: Vec<u8> => "key-signature",
        }
        SPlayPong {
            id: i32 => "id",
        }
        SRecipeBookChangeSettings {
            book_type: i32 => "book-type",
            is_open: bool => "is-open",
            is_filtering: bool => "is-filtering",
        }
        SRecipeBookSeenRecipe {
            recipe_display_id: i32 => "recipe-display-id",
        }
        SRenameItem {
            item_name: String => "item-name",
        }
        SPlayResourcePack {
            uuid: Uuid => "uuid",
            result: i32 => "result",
        }
        SSelectTrade {
            selected_slot: i32 => "selected-slot",
        }
        SSetBeacon {
            primary_effect: Option<i32> => "primary-effect",
            secondary_effect: Option<i32> => "secondary-effect",
        }
        SSetCommandBlock {
            pos: (i32, i32, i32) => "pos",
            command: String => "command",
            mode: i32 => "mode",
            flags: u8 => "flags",
        }
        SSetCommandMinecart {
            entity_id: i32 => "entity-id",
            command: String => "command",
            track_output: bool => "track-output",
        }
        SSetCreativeSlot {
            slot: i32 => "slot",
            clicked_item: String => "clicked-item",
        }
        GameRuleEntry {
            game_rule_key: String => "game-rule-key",
            value: String => "value",
        }
        SSetGameRule {
            entries: Vec<GameRuleEntry> => "entries",
        }
        SSetHeldItem {
            slot: i32 => "slot",
        }
        SSetJigsawBlock {
            pos: (i32, i32, i32) => "pos",
            name: String => "name",
            target: String => "target",
            pool: String => "pool",
            final_state: String => "final-state",
            joint: String => "joint",
            selection_priority: i32 => "selection-priority",
            placement_priority: i32 => "placement-priority",
        }
        SSetStructureBlock {
            location: (i32, i32, i32) => "location",
            action: i32 => "action",
            mode: i32 => "mode",
            name: String => "name",
            offset_x: u8 => "offset-x",
            offset_y: u8 => "offset-y",
            offset_z: u8 => "offset-z",
            size_x: u8 => "size-x",
            size_y: u8 => "size-y",
            size_z: u8 => "size-z",
            mirror: i32 => "mirror",
            rotation: i32 => "rotation",
            metadata: String => "metadata",
            integrity: f32 => "integrity",
            seed: i64 => "seed",
            flags: u8 => "flags",
        }
        SSetTestBlock {
            position: (i32, i32, i32) => "position",
            mode: TestBlockMode => "mode",
            message: String => "message",
        }
        SSpectateEntity {
            target: i32 => "target",
        }
        STeleportToEntity {
            target: Uuid => "target",
        }
        STestInstanceBlockAction {
            pos: (i32, i32, i32) => "pos",
            action: TestInstanceBlockAction => "action",
            data: TestInstanceBlockData => "data",
        }
        VarIntVector3 {
            x: i32 => "x",
            y: i32 => "y",
            z: i32 => "z",
        }
        TestInstanceBlockData {
            test: Option<String> => "test",
            size: VarIntVector3 => "size",
            rotation: String => "rotation",
            ignore_entities: bool => "ignore-entities",
            status: TestInstanceBlockStatus => "status",
            error_message: Option<String> => "error-message",
        }
        SUpdateSign {
            location: (i32, i32, i32) => "location",
            is_front_text: bool => "is-front-text",
            line_1: String => "line-1",
            line_2: String => "line-2",
            line_3: String => "line-3",
            line_4: String => "line-4",
        }
        SUseItem {
            hand: i32 => "hand",
            sequence: i32 => "sequence",
            yaw: f32 => "yaw",
            pitch: f32 => "pitch",
        }
        SUseItemOn {
            hand: i32 => "hand",
            position: (i32, i32, i32) => "position",
            face: i32 => "face",
            cursor_pos: (f64, f64, f64) => "cursor-pos",
            inside_block: bool => "inside-block",
            is_against_world_border: bool => "is-against-world-border",
            sequence: i32 => "sequence",
        }
        StatusSStatusPingRequest {
            payload: i64 => "payload",
        }
        ConfigCConfigAddResourcePack {
            uuid: Uuid => "uuid",
            url: String => "url",
            hash: String => "hash",
            forced: bool => "forced",
            prompt_message: Option<String> => "prompt-message",
        }
        ConfigCCodeOfConduct {
            code_of_conduct: String => "code-of-conduct",
        }
        ConfigCConfigDisconnect {
            reason: String => "reason",
        }
        ConfigCCookieRequest {
            key: String => "key",
        }
        ConfigCConfigCustomReportDetails {
            details: Vec<(String, String)> => "details",
        }
        ConfigCFeatureFlags {
            features: Vec<String> => "features",
        }
        ConfigCKnownPacks {
            known_packs: Vec<String> => "known-packs",
        }
        ConfigCConfigPing {
            id: i32 => "id",
        }
        ConfigCPluginMessage {
            channel: String => "channel",
            data: Vec<u8> => "data",
        }
        ConfigCConfigPostEffects {
            effects: Vec<String> => "effects",
        }
        ConfigCRegistryData {
            registry_id: String => "registry-id",
            entries: Vec<String> => "entries",
        }
        ConfigCConfigRemoveResourcePack {
            uuid: Option<Uuid> => "uuid",
        }
        ConfigCConfigServerLinks {
            links: Vec<String> => "links",
        }
        ConfigCConfigShowDialog {
            dialog: String => "dialog",
        }
        ConfigCStoreCookie {
            key: String => "key",
            payload: Vec<u8> => "payload",
        }
        ConfigCTransfer {
            host: String => "host",
            port: i32 => "port",
        }
        ConfigCUpdateTags {
            tags: Vec<String> => "tags",
        }
        LoginCLoginCookieRequest {
            key: String => "key",
        }
        LoginCLoginDisconnect {
            json_reason: String => "json-reason",
        }
        LoginCLoginPluginRequest {
            message_id: i32 => "message-id",
            channel: String => "channel",
            data: Vec<u8> => "data",
        }
        LoginCSetCompression {
            threshold: i32 => "threshold",
        }
        CAcknowledgeBlockChange {
            sequence_id: i32 => "sequence-id",
        }
        CActionBar {
            action_bar: String => "action-bar",
        }
        CAddResourcePack {
            uuid: Uuid => "uuid",
            url: String => "url",
            hash: String => "hash",
            forced: bool => "forced",
            prompt_message: Option<String> => "prompt-message",
        }
        CAwardStats {
            stats: Vec<Statistic> => "stats",
        }
        Statistic {
            category_id: i32 => "category-id",
            statistic_id: i32 => "statistic-id",
            value: i32 => "value",
        }
        CSetBlockDestroyStage {
            entity_id: i32 => "entity-id",
            location: (i32, i32, i32) => "location",
            destroy_stage: u8 => "destroy-stage",
        }
        CBlockEntityData {
            location: (i32, i32, i32) => "location",
            r_type: i32 => "r-type",
            nbt_data: Vec<u8> => "nbt-data",
        }
        CBlockEvent {
            location: (i32, i32, i32) => "location",
            action_id: u8 => "action-id",
            action_parameter: u8 => "action-parameter",
            block_type: i32 => "block-type",
        }
        CBlockUpdate {
            location: (i32, i32, i32) => "location",
            state_id: i32 => "state-id",
        }
        CBossEvent {
            uuid: Uuid => "uuid",
            action: BosseventAction => "action",
        }
        BosseventActionAdd {
            title: String => "title",
            health: f32 => "health",
            color: i32 => "color",
            division: i32 => "division",
            flags: u8 => "flags",
        }
        BosseventActionUpdateStyle {
            color: i32 => "color",
            dividers: i32 => "dividers",
        }
        CCenterChunk {
            chunk_x: i32 => "chunk-x",
            chunk_z: i32 => "chunk-z",
        }
        CChangeDifficulty {
            difficulty: u8 => "difficulty",
            locked: bool => "locked",
        }
        CChunkBatchEnd {
            batch_size: i32 => "batch-size",
        }
        ChunkBiomeEntry {
            chunk_x: i32 => "chunk-x",
            chunk_z: i32 => "chunk-z",
            data: Vec<u8> => "data",
        }
        CChunksBiomes {
            chunks: Vec<ChunkBiomeEntry> => "chunks",
        }
        CClearTitle {
            reset: bool => "reset",
        }
        CCloseContainer {
            sync_id: i32 => "sync-id",
        }
        CCombatDeath {
            player_id: i32 => "player-id",
            message: String => "message",
        }
        CCombatEnd {
            duration_ticks: i32 => "duration-ticks",
        }
        CCommandSuggestions {
            id: i32 => "id",
            start: i32 => "start",
            length: i32 => "length",
            matches: Vec<CommandSuggestion> => "matches",
        }
        CommandSuggestion {
            suggestion: String => "suggestion",
            tooltip: Option<String> => "tooltip",
        }
        CCommands {
            nodes: Vec<ProtoNode> => "nodes",
            root_node_index: i32 => "root-node-index",
        }
        ProtoNode {
            children: Vec<i32> => "children",
            node_type: ProtoNodeType => "node-type",
        }
        ProtoNodeTypeLiteral {
            name: String => "name",
            is_executable: bool => "is-executable",
            redirect_target: Option<i32> => "redirect-target",
            restricted: bool => "restricted",
        }
        ProtoNodeTypeArgument {
            name: String => "name",
            is_executable: bool => "is-executable",
            redirect_target: Option<i32> => "redirect-target",
            parser: ArgumentType => "parser",
            override_suggestion_type: Option<SuggestionProviders> => "override-suggestion-type",
            restricted: bool => "restricted",
        }
        ArgumentTypeFloat {
            min: Option<f32> => "min",
            max: Option<f32> => "max",
        }
        ArgumentTypeDouble {
            min: Option<f64> => "min",
            max: Option<f64> => "max",
        }
        ArgumentTypeInteger {
            min: Option<i32> => "min",
            max: Option<i32> => "max",
        }
        ArgumentTypeLong {
            min: Option<i64> => "min",
            max: Option<i64> => "max",
        }
        ArgumentTypeEntity {
            flags: u8 => "flags",
        }
        ArgumentTypeScoreHolder {
            flags: u8 => "flags",
        }
        ArgumentTypeTime {
            min: i32 => "min",
        }
        ArgumentTypeResourceOrTag {
            identifier: String => "identifier",
        }
        ArgumentTypeResourceOrTagKey {
            identifier: String => "identifier",
        }
        ArgumentTypeResource {
            identifier: String => "identifier",
        }
        ArgumentTypeResourceKey {
            identifier: String => "identifier",
        }
        CPlayCookieRequest {
            key: String => "key",
        }
        CCustomChatCompletions {
            action: i32 => "action",
            entries: Vec<String> => "entries",
        }
        CCustomPayload {
            channel: String => "channel",
            data: Vec<u8> => "data",
        }
        CPlayCustomReportDetails {
            details: Vec<(String, String)> => "details",
        }
        CDamageEvent {
            entity_id: i32 => "entity-id",
            source_type_id: i32 => "source-type-id",
            source_cause_id: i32 => "source-cause-id",
            source_direct_id: i32 => "source-direct-id",
            source_position: Option<(f64, f64, f64)> => "source-position",
        }
        CDebugBlockValue {
            pos: (i32, i32, i32) => "pos",
            name: String => "name",
            value: String => "value",
        }
        CDebugChunkValue {
            chunk_pos: (f64, f64) => "chunk-pos",
            name: String => "name",
            value: String => "value",
        }
        CDebugEntityValue {
            entity_id: i32 => "entity-id",
            name: String => "name",
            value: String => "value",
        }
        CDebugEvent {
            name: String => "name",
            data: Vec<u8> => "data",
        }
        CDebugSample {
            sample: Vec<i64> => "sample",
            sample_type: i32 => "sample-type",
        }
        CDeleteChat {
            signature_id: i32 => "signature-id",
            signature: Option<Vec<u8>> => "signature",
        }
        CPlayDisconnect {
            reason: String => "reason",
        }
        CDisguisedChatMessage {
            message: String => "message",
            chat_type: i32 => "chat-type",
            sender_name: String => "sender-name",
            target_name: Option<String> => "target-name",
        }
        CDisplayObjective {
            position: i32 => "position",
            score_name: String => "score-name",
        }
        CEntityAnimation {
            entity_id: i32 => "entity-id",
            animation: u8 => "animation",
        }
        CSetEntityMetadata {
            entity_id: i32 => "entity-id",
            metadata: Vec<u8> => "metadata",
        }
        CEntitySoundEffect {
            sound_event: String => "sound-event",
            sound_category: i32 => "sound-category",
            entity_id: i32 => "entity-id",
            volume: f32 => "volume",
            pitch: f32 => "pitch",
            seed: i64 => "seed",
        }
        CEntityStatus {
            entity_id: i32 => "entity-id",
            entity_status: u8 => "entity-status",
        }
        CEntityVelocity {
            entity_id: i32 => "entity-id",
            velocity: String => "velocity",
        }
        CExplosion {
            center: (f64, f64, f64) => "center",
            radius: f32 => "radius",
            block_count: i32 => "block-count",
            knockback: Option<(f64, f64, f64)> => "knockback",
            particle: i32 => "particle",
            sound: String => "sound",
            block_particles_pool_size: i32 => "block-particles-pool-size",
        }
        CGameEvent {
            event: u8 => "event",
            value: f32 => "value",
        }
        CGameRuleValues {
            rules: Vec<(String, String)> => "rules",
        }
        CGameTestHighlightPos {
            pos: (i32, i32, i32) => "pos",
            color: i32 => "color",
            label: String => "label",
            duration_ms: i32 => "duration-ms",
        }
        CHeadRot {
            entity_id: i32 => "entity-id",
            head_yaw: u8 => "head-yaw",
        }
        CHurtAnimation {
            entity_id: i32 => "entity-id",
            yaw: f32 => "yaw",
        }
        CInitializeWorldBorder {
            x: f64 => "x",
            z: f64 => "z",
            old_diameter: f64 => "old-diameter",
            new_diameter: f64 => "new-diameter",
            speed: i64 => "speed",
            portal_teleport_boundary: i32 => "portal-teleport-boundary",
            warning_blocks: i32 => "warning-blocks",
            warning_time: i32 => "warning-time",
        }
        CItemCooldown {
            group: String => "group",
            cooldown: i32 => "cooldown",
        }
        CKeepAlive {
            keep_alive_id: i64 => "keep-alive-id",
        }
        CLevelEvent {
            event: i32 => "event",
            location: (i32, i32, i32) => "location",
            data: i32 => "data",
            disable_relative_volume: bool => "disable-relative-volume",
        }
        CLightUpdate {
            chunk_x: i32 => "chunk-x",
            chunk_z: i32 => "chunk-z",
            light_data: LightData => "light-data",
        }
        LightData {
            trust_edges: bool => "trust-edges",
            sky_light_mask: Vec<i64> => "sky-light-mask",
            block_light_mask: Vec<i64> => "block-light-mask",
            empty_sky_light_mask: Vec<i64> => "empty-sky-light-mask",
            empty_block_light_mask: Vec<i64> => "empty-block-light-mask",
            sky_light_arrays: Vec<Vec<u8>> => "sky-light-arrays",
            block_light_arrays: Vec<Vec<u8>> => "block-light-arrays",
        }
        CLogin {
            entity_id: i32 => "entity-id",
            is_hardcore: bool => "is-hardcore",
            dimension_names: Vec<String> => "dimension-names",
            max_players: i32 => "max-players",
            view_distance: i32 => "view-distance",
            simulated_distance: i32 => "simulated-distance",
            reduced_debug_info: bool => "reduced-debug-info",
            enabled_respawn_screen: bool => "enabled-respawn-screen",
            limited_crafting: bool => "limited-crafting",
            spawn_data: PlayerSpawnData => "spawn-data",
            online_mode: bool => "online-mode",
            enforce_secure_chat: bool => "enforce-secure-chat",
        }
        CMapItemData {
            map_id: i32 => "map-id",
            scale: u8 => "scale",
            tracking_position: bool => "tracking-position",
            locked: bool => "locked",
            icons: Option<Vec<MapIcon>> => "icons",
            data: Option<MapPatch> => "data",
        }
        MapIcon {
            icon_type: i32 => "icon-type",
            x: u8 => "x",
            z: u8 => "z",
            direction: u8 => "direction",
            display_name: Option<String> => "display-name",
        }
        MapPatch {
            columns: u8 => "columns",
            rows: u8 => "rows",
            x: u8 => "x",
            z: u8 => "z",
            data: Vec<u8> => "data",
        }
        MerchantOffer {
            base_cost_a: String => "base-cost-a",
            output: String => "output",
            cost_b: Option<String> => "cost-b",
            reward_exp: bool => "reward-exp",
            uses: i32 => "uses",
            max_uses: i32 => "max-uses",
            xp: i32 => "xp",
            special_price: i32 => "special-price",
            price_multiplier: f32 => "price-multiplier",
            demand: i32 => "demand",
        }
        CMerchantOffers {
            window_id: i32 => "window-id",
            offers: Vec<MerchantOffer> => "offers",
            villager_level: i32 => "villager-level",
            experience: i32 => "experience",
            is_regular_villager: bool => "is-regular-villager",
            can_restock: bool => "can-restock",
        }
        MinecartStep {
            position: (f64, f64, f64) => "position",
            movement: (f64, f64, f64) => "movement",
            yaw: f32 => "yaw",
            pitch: f32 => "pitch",
            weight: f32 => "weight",
        }
        CMoveMinecartAlongTrack {
            entity_id: i32 => "entity-id",
            steps: Vec<MinecartStep> => "steps",
        }
        CMoveVehicle {
            x: f64 => "x",
            y: f64 => "y",
            z: f64 => "z",
            yaw: f32 => "yaw",
            pitch: f32 => "pitch",
        }
        CMultiBlockUpdate {
            chunk_section: (f64, f64, f64) => "chunk-section",
            suppress_light_updates: bool => "suppress-light-updates",
            updates: Vec<((i32, i32, i32), String)> => "updates",
        }
        COpenBook {
            hand: i32 => "hand",
        }
        COpenMountScreen {
            window_id: u8 => "window-id",
            slot_count: i32 => "slot-count",
            entity_id: i32 => "entity-id",
        }
        COpenScreen {
            sync_id: i32 => "sync-id",
            window_type: i32 => "window-type",
            window_title: String => "window-title",
        }
        COpenSignEditor {
            location: (i32, i32, i32) => "location",
            is_front_text: bool => "is-front-text",
        }
        CParticle {
            force_spawn: bool => "force-spawn",
            important: bool => "important",
            position: (f64, f64, f64) => "position",
            offset: (f64, f64, f64) => "offset",
            max_speed: f32 => "max-speed",
            particle_count: i32 => "particle-count",
            particle_id: i32 => "particle-id",
            data: Vec<u8> => "data",
        }
        CPlayPing {
            id: i32 => "id",
        }
        CPingResponse {
            payload: i64 => "payload",
        }
        CPlaceGhostRecipe {
            window_id: u8 => "window-id",
            recipe_id: String => "recipe-id",
        }
        CPlayerAbilities {
            flags: u8 => "flags",
            flying_speed: f32 => "flying-speed",
            field_of_view: f32 => "field-of-view",
        }
        PlayerActionAddPlayer {
            name: String => "name",
            properties: Vec<Property> => "properties",
        }
        InitChat {
            session_id: Uuid => "session-id",
            expires_at: i64 => "expires-at",
            public_key: Vec<u8> => "public-key",
            signature: Vec<u8> => "signature",
        }
        CPlayerChatMessage {
            global_index: i32 => "global-index",
            sender: Uuid => "sender",
            index: i32 => "index",
            message_signature: Option<Vec<u8>> => "message-signature",
            message: String => "message",
            timestamp: i64 => "timestamp",
            salt: i64 => "salt",
            previous_messages: Vec<PreviousMessage> => "previous-messages",
            unsigned_content: Option<String> => "unsigned-content",
            filter_type: FilterType => "filter-type",
            chat_type: i32 => "chat-type",
            sender_name: String => "sender-name",
            target_name: Option<String> => "target-name",
        }
        PreviousMessage {
            id: i32 => "id",
            signature: Option<Vec<u8>> => "signature",
        }
        CPlayerInfoUpdate {
            actions: u8 => "actions",
            players: Vec<Player> => "players",
        }
        Player {
            uuid: Uuid => "uuid",
            actions: Vec<PlayerAction> => "actions",
        }
        CPlayerLookAt {
            from_anchor: i32 => "from-anchor",
            target_x: f64 => "target-x",
            target_y: f64 => "target-y",
            target_z: f64 => "target-z",
            entity: Option<(i32, i32)> => "entity",
        }
        CPlayerPosition {
            teleport_id: i32 => "teleport-id",
            position: (f64, f64, f64) => "position",
            delta: (f64, f64, f64) => "delta",
            yaw: f32 => "yaw",
            pitch: f32 => "pitch",
            relatives: Vec<String> => "relatives",
        }
        CRemovePlayerInfo {
            players: Vec<Uuid> => "players",
        }
        CPlayerRotation {
            yaw: f32 => "yaw",
            pitch: f32 => "pitch",
        }
        PlayerSpawnData {
            dimension: String => "dimension",
            hashed_seed: i64 => "hashed-seed",
            game_mode: u8 => "game-mode",
            previous_gamemode: u8 => "previous-gamemode",
            debug: bool => "debug",
            is_flat: bool => "is-flat",
            death_dimension_name: Option<(String, (i32, i32, i32))> => "death-dimension-name",
            portal_cooldown: i32 => "portal-cooldown",
            sealevel: i32 => "sealevel",
        }
        CPlayerSpawnPosition {
            dimension_name: String => "dimension-name",
            location: (i32, i32, i32) => "location",
            yaw: f32 => "yaw",
            pitch: f32 => "pitch",
        }
        CPostEffects {
            effects: Vec<String> => "effects",
        }
        CProjectilePower {
            entity_id: i32 => "entity-id",
            x_power: f64 => "x-power",
            y_power: f64 => "y-power",
            z_power: f64 => "z-power",
        }
        CRecipeBookAdd {
            replace: bool => "replace",
        }
        CRecipeBookRemove {
            recipes: Vec<i32> => "recipes",
        }
        CRecipeBookSettings {
            crafting_open: bool => "crafting-open",
            crafting_filtering: bool => "crafting-filtering",
            furnace_open: bool => "furnace-open",
            furnace_filtering: bool => "furnace-filtering",
            blast_furnace_open: bool => "blast-furnace-open",
            blast_furnace_filtering: bool => "blast-furnace-filtering",
            smoker_open: bool => "smoker-open",
            smoker_filtering: bool => "smoker-filtering",
        }
        CRemoveEntities {
            entity_ids: Vec<i32> => "entity-ids",
        }
        CRemoveMobEffect {
            entity_id: i32 => "entity-id",
            effect_id: i32 => "effect-id",
        }
        CRemoveResourcePack {
            uuid: Option<Uuid> => "uuid",
        }
        CResetScore {
            entity_name: String => "entity-name",
            objective_name: Option<String> => "objective-name",
        }
        CRespawn {
            player_spawn_info: PlayerSpawnData => "player-spawn-info",
            data_kept: u8 => "data-kept",
        }
        CSelectAdvancementsTab {
            tab_id: Option<String> => "tab-id",
        }
        CServerData {
            motd: String => "motd",
            icon_base64: Option<String> => "icon-base64",
        }
        CPlayServerLinks {
            links: Vec<String> => "links",
        }
        CSetBorderCenter {
            x: f64 => "x",
            z: f64 => "z",
        }
        CSetBorderLerpSize {
            old_diameter: f64 => "old-diameter",
            new_diameter: f64 => "new-diameter",
            speed: i64 => "speed",
        }
        CSetBorderSize {
            diameter: f64 => "diameter",
        }
        CSetBorderWarningDelay {
            warning_time: i32 => "warning-time",
        }
        CSetBorderWarningDistance {
            warning_blocks: i32 => "warning-blocks",
        }
        CSetCamera {
            camera_id: i32 => "camera-id",
        }
        CSetChunkCacheRadius {
            radius: i32 => "radius",
        }
        CSetContainerContent {
            window_id: i32 => "window-id",
            state_id: i32 => "state-id",
            slot_data: Vec<String> => "slot-data",
            carried_item: String => "carried-item",
        }
        CSetContainerProperty {
            window_id: i32 => "window-id",
            property: i32 => "property",
            value: i32 => "value",
        }
        CSetContainerSlot {
            window_id: u8 => "window-id",
            state_id: i32 => "state-id",
            slot: i32 => "slot",
            slot_data: String => "slot-data",
        }
        CSetCursorItem {
            stack: String => "stack",
        }
        CSetEntityLink {
            attached_entity_id: i32 => "attached-entity-id",
            holding_entity_id: i32 => "holding-entity-id",
            leash: bool => "leash",
        }
        CSetEquipment {
            entity_id: i32 => "entity-id",
            equipment: Vec<(u8, String)> => "equipment",
        }
        CSetExperience {
            progress: f32 => "progress",
            level: i32 => "level",
            total_experience: i32 => "total-experience",
        }
        CSetHealth {
            health: f32 => "health",
            food: i32 => "food",
            food_saturation: f32 => "food-saturation",
        }
        CSetPassengers {
            entity_id: i32 => "entity-id",
            passengers: Vec<i32> => "passengers",
        }
        CSetPlayerInventory {
            slot: i32 => "slot",
            item: String => "item",
        }
        TeamParameters {
            display_name: String => "display-name",
            options: u8 => "options",
            nametag_visibility: String => "nametag-visibility",
            collision_rule: String => "collision-rule",
            color: i32 => "color",
            player_prefix: String => "player-prefix",
            player_suffix: String => "player-suffix",
        }
        CSetPlayerTeam {
            team_name: String => "team-name",
            method: TeamMethod => "method",
            parameters: Option<TeamParameters> => "parameters",
            players: Vec<String> => "players",
        }
        CSetSimulationDistance {
            simulation_distance: i32 => "simulation-distance",
        }
        CUpdateTime {
            game_time: i64 => "game-time",
            clock_updates: Vec<(i32, i64, f32, f32)> => "clock-updates",
        }
        CTitleText {
            title: String => "title",
        }
        CTitleAnimation {
            fade_in_ticks: i32 => "fade-in-ticks",
            stay_ticks: i32 => "stay-ticks",
            fade_out_ticks: i32 => "fade-out-ticks",
        }
        CPlayShowDialog {
            dialog: String => "dialog",
        }
        CSoundEffect {
            sound_event: String => "sound-event",
            sound_category: i32 => "sound-category",
            position: (f64, f64, f64) => "position",
            volume: f32 => "volume",
            pitch: f32 => "pitch",
            seed: i64 => "seed",
        }
        CSpawnEntity {
            entity_id: i32 => "entity-id",
            entity_uuid: Uuid => "entity-uuid",
            r_type: i32 => "r-type",
            position: (f64, f64, f64) => "position",
            velocity: String => "velocity",
            pitch: u8 => "pitch",
            yaw: u8 => "yaw",
            head_yaw: u8 => "head-yaw",
            data: i32 => "data",
        }
        CStopSound {
            sound_id: Option<String> => "sound-id",
            category: Option<String> => "category",
        }
        CStoreCookie {
            key: String => "key",
            payload: Vec<u8> => "payload",
        }
        CSubtitle {
            subtitle: String => "subtitle",
        }
        CTabList {
            header: String => "header",
            footer: String => "footer",
        }
        CTagQueryResponse {
            transaction_id: i32 => "transaction-id",
            nbt_bytes: Vec<u8> => "nbt-bytes",
        }
        CTakeItemEntity {
            entity_id: i32 => "entity-id",
            collector_entity_id: i32 => "collector-entity-id",
            stack_amount: i32 => "stack-amount",
        }
        CTeleportEntity {
            entity_id: i32 => "entity-id",
            position: (f64, f64, f64) => "position",
            delta: (f64, f64, f64) => "delta",
            yaw: f32 => "yaw",
            pitch: f32 => "pitch",
            relatives: Vec<String> => "relatives",
            on_ground: bool => "on-ground",
        }
        CTestInstanceBlockStatus {
            pos: (i32, i32, i32) => "pos",
            status: i32 => "status",
            message: Option<String> => "message",
        }
        CTickingState {
            tick_rate: f32 => "tick-rate",
            is_frozen: bool => "is-frozen",
        }
        CTickingStep {
            tick_steps: i32 => "tick-steps",
        }
        CTransfer {
            host: String => "host",
            port: i32 => "port",
        }
        CUnloadChunk {
            x: i32 => "x",
            z: i32 => "z",
        }
        CUpdateAdvancements {
            reset: bool => "reset",
            added: Vec<String> => "added",
            removed: Vec<String> => "removed",
            progress: Vec<String> => "progress",
            show_advancements: bool => "show-advancements",
        }
        CUpdateAttributes {
            entity_id: i32 => "entity-id",
            properties: Vec<Property> => "properties",
        }
        Property {
            id: i32 => "id",
            value: f64 => "value",
            modifiers: Vec<AttributeModifier> => "modifiers",
        }
        AttributeModifier {
            id: String => "id",
            amount: f64 => "amount",
            operation: u8 => "operation",
        }
        CUpdateEntityPos {
            entity_id: i32 => "entity-id",
            delta: (f64, f64, f64) => "delta",
            on_ground: bool => "on-ground",
        }
        CUpdateEntityPosRot {
            entity_id: i32 => "entity-id",
            delta: (f64, f64, f64) => "delta",
            yaw: u8 => "yaw",
            pitch: u8 => "pitch",
            on_ground: bool => "on-ground",
        }
        CUpdateEntityRot {
            entity_id: i32 => "entity-id",
            yaw: u8 => "yaw",
            pitch: u8 => "pitch",
            on_ground: bool => "on-ground",
        }
        CUpdateMobEffect {
            entity_id: i32 => "entity-id",
            effect_id: i32 => "effect-id",
            amplifier: i32 => "amplifier",
            duration: i32 => "duration",
            flags: u8 => "flags",
        }
        CUpdateObjectives {
            objective_name: String => "objective-name",
            mode: u8 => "mode",
            display_name: String => "display-name",
            render_type: i32 => "render-type",
            number_format: Option<String> => "number-format",
        }
        CUpdateRecipes {
            raw_data: Vec<u8> => "raw-data",
        }
        CUpdateScore {
            entity_name: String => "entity-name",
            objective_name: String => "objective-name",
            value: i32 => "value",
            display_name: Option<String> => "display-name",
            number_format: Option<String> => "number-format",
        }
        WaypointTargetChunk {
            x: i32 => "x",
            z: i32 => "z",
        }
        WaypointIcon {
            style: Option<String> => "style",
            color: i32 => "color",
        }
        TrackedWaypoint {
            identifier: Uuid => "identifier",
            icon: Option<WaypointIcon> => "icon",
            target: WaypointTarget => "target",
        }
        CWaypoint {
            operation: WaypointOperation => "operation",
            waypoint: TrackedWaypoint => "waypoint",
        }
        CWorldEvent {
            event: i32 => "event",
            location: (i32, i32, i32) => "location",
            data: i32 => "data",
            disable_relative_volume: bool => "disable-relative-volume",
        }
        StatusCPingResponse {
            payload: i64 => "payload",
        }
        StatusCStatusResponse {
            json_response: String => "json-response",
        }
        Uuid {
            high: u64 => "high",
            low: u64 => "low",
        }
    }
    enums {
        SlotActionType {
            Pickup => "pickup",
            QuickMove => "quick-move",
            Swap => "swap",
            Clone => "clone",
            Throw => "throw",
            QuickCraft => "quick-craft",
            PickupAll => "pickup-all",
        }
        Action {
            StartSneaking => "start-sneaking",
            StopSneaking => "stop-sneaking",
            LeaveBed => "leave-bed",
            StartSprinting => "start-sprinting",
            StopSprinting => "stop-sprinting",
            StartHorseJump => "start-horse-jump",
            StopHorseJump => "stop-horse-jump",
            OpenVehicleInventory => "open-vehicle-inventory",
            StartFlyingElytra => "start-flying-elytra",
        }
        TestBlockMode {
            Start => "start",
            Log => "log",
            Fail => "fail",
            Accept => "accept",
        }
        TestInstanceBlockAction {
            Init => "init",
            Query => "query",
            Set => "set",
            Reset => "reset",
            Save => "save",
            Export => "export",
            Run => "run",
        }
        TestInstanceBlockStatus {
            Cleared => "cleared",
            Running => "running",
            Success => "success",
            Failed => "failed",
        }
        StringProtoArgBehavior {
            SingleWord => "single-word",
            QuotablePhrase => "quotable-phrase",
            GreedyPhrase => "greedy-phrase",
        }
        SuggestionProviders {
            AskServer => "ask-server",
            AllRecipes => "all-recipes",
            AvailableSounds => "available-sounds",
            SummonableEntities => "summonable-entities",
        }
        TeamMethod {
            Create => "create",
            Remove => "remove",
            Update => "update",
            AddPlayers => "add-players",
            RemovePlayers => "remove-players",
        }
        WaypointOperation {
            Track => "track",
            Untrack => "untrack",
            Update => "update",
        }
    }
    variants {
        SSeenAdvancement {
            OpenTab(value: String) => "open-tab",
            CloseTab => "close-tab",
        }
        BosseventAction {
            Add(value: BosseventActionAdd) => "add",
            Remove => "remove",
            UpdateHealth(value: f32) => "update-health",
            UpdateTile(value: String) => "update-tile",
            UpdateStyle(value: BosseventActionUpdateStyle) => "update-style",
            UpdateFlags(value: u8) => "update-flags",
        }
        ProtoNodeType {
            Root => "root",
            Literal(value: ProtoNodeTypeLiteral) => "literal",
            Argument(value: ProtoNodeTypeArgument) => "argument",
        }
        ArgumentType {
            Bool => "bool",
            Float(value: ArgumentTypeFloat) => "float",
            Double(value: ArgumentTypeDouble) => "double",
            Integer(value: ArgumentTypeInteger) => "integer",
            Long(value: ArgumentTypeLong) => "long",
            String(value: StringProtoArgBehavior) => "string",
            Entity(value: ArgumentTypeEntity) => "entity",
            GameProfile => "game-profile",
            BlockPos => "block-pos",
            ColumnPos => "column-pos",
            Vec3 => "vec3",
            Vec2 => "vec2",
            BlockState => "block-state",
            BlockPredicate => "block-predicate",
            ItemStack => "item-stack",
            ItemPredicate => "item-predicate",
            Color => "color",
            HexColor => "hex-color",
            Component => "component",
            Style => "style",
            Message => "message",
            NbtCompound => "nbt-compound",
            NbtTag => "nbt-tag",
            NbtPath => "nbt-path",
            Objective => "objective",
            ObjectiveCriteria => "objective-criteria",
            Operation => "operation",
            Particle => "particle",
            Angle => "angle",
            Rotation => "rotation",
            ScoreboardSlot => "scoreboard-slot",
            ScoreHolder(value: ArgumentTypeScoreHolder) => "score-holder",
            Swizzle => "swizzle",
            Team => "team",
            ItemSlot => "item-slot",
            ItemSlots => "item-slots",
            ResourceLocation => "resource-location",
            Function => "function",
            EntityAnchor => "entity-anchor",
            IntRange => "int-range",
            FloatRange => "float-range",
            Dimension => "dimension",
            Gamemode => "gamemode",
            Time(value: ArgumentTypeTime) => "time",
            ResourceOrTag(value: ArgumentTypeResourceOrTag) => "resource-or-tag",
            ResourceOrTagKey(value: ArgumentTypeResourceOrTagKey) => "resource-or-tag-key",
            Resource(value: ArgumentTypeResource) => "resource",
            ResourceKey(value: ArgumentTypeResourceKey) => "resource-key",
            ResourceSelector => "resource-selector",
            TemplateMirror => "template-mirror",
            TemplateRotation => "template-rotation",
            Heightmap => "heightmap",
            LootTable => "loot-table",
            LootPredicate => "loot-predicate",
            LootModifier => "loot-modifier",
            Dialog => "dialog",
            Uuid => "uuid",
        }
        PlayerAction {
            AddPlayer(value: PlayerActionAddPlayer) => "add-player",
            InitializeChat(value: Option<InitChat>) => "initialize-chat",
            UpdateGameMode(value: i32) => "update-game-mode",
            UpdateListed(value: bool) => "update-listed",
            UpdateLatency(value: i32) => "update-latency",
            UpdateDisplayName(value: Option<String>) => "update-display-name",
            UpdateListOrder(value: i32) => "update-list-order",
            UpdateHat(value: bool) => "update-hat",
        }
        FilterType {
            PassThrough => "pass-through",
            FullyFiltered => "fully-filtered",
            PartiallyFiltered(value: Vec<i64>) => "partially-filtered",
        }
        WaypointTarget {
            Position(value: (i32, i32, i32)) => "position",
            Chunk(value: WaypointTargetChunk) => "chunk",
            Azimuth(value: f32) => "azimuth",
            Empty => "empty",
        }
        ServerboundPacket {
            ConfigSAcceptCodeOfConduct => "config-s-accept-code-of-conduct",
            ConfigSAcknowledgeFinishConfig => "config-s-acknowledge-finish-config",
            ConfigSClientInformationConfig(value: ConfigSClientInformationConfig) => "config-s-client-information-config",
            ConfigSConfigCookieResponse(value: ConfigSConfigCookieResponse) => "config-s-config-cookie-response",
            ConfigSCustomClickAction(value: ConfigSCustomClickAction) => "config-s-custom-click-action",
            ConfigSKeepAlive(value: ConfigSKeepAlive) => "config-s-keep-alive",
            ConfigSKnownPacks(value: ConfigSKnownPacks) => "config-s-known-packs",
            ConfigSPluginMessage(value: ConfigSPluginMessage) => "config-s-plugin-message",
            ConfigSConfigPong(value: ConfigSConfigPong) => "config-s-config-pong",
            ConfigSConfigResourcePack(value: ConfigSConfigResourcePack) => "config-s-config-resource-pack",
            LoginSLoginCookieResponse(value: LoginSLoginCookieResponse) => "login-s-login-cookie-response",
            LoginSLoginAcknowledged => "login-s-login-acknowledged",
            LoginSLoginStart(value: LoginSLoginStart) => "login-s-login-start",
            LoginSLoginPluginResponse(value: LoginSLoginPluginResponse) => "login-s-login-plugin-response",
            SAttack(value: SAttack) => "s-attack",
            SBlockEntityTagQuery(value: SBlockEntityTagQuery) => "s-block-entity-tag-query",
            SBundleItemSelected(value: SBundleItemSelected) => "s-bundle-item-selected",
            SChangeDifficulty(value: SChangeDifficulty) => "s-change-difficulty",
            SChangeGameMode(value: SChangeGameMode) => "s-change-game-mode",
            SChatAck(value: SChatAck) => "s-chat-ack",
            SChatCommand(value: SChatCommand) => "s-chat-command",
            SChatCommandSigned(value: SChatCommandSigned) => "s-chat-command-signed",
            SChatMessage(value: SChatMessage) => "s-chat-message",
            SChunkBatch(value: SChunkBatch) => "s-chunk-batch",
            SClickSlot(value: SClickSlot) => "s-click-slot",
            SClientCommand(value: SClientCommand) => "s-client-command",
            SClientInformationPlay(value: SClientInformationPlay) => "s-client-information-play",
            SClientTickEnd => "s-client-tick-end",
            SCloseContainer(value: SCloseContainer) => "s-close-container",
            SCommandSuggestion(value: SCommandSuggestion) => "s-command-suggestion",
            SConfigurationAcknowledged => "s-configuration-acknowledged",
            SContainerButtonClick(value: SContainerButtonClick) => "s-container-button-click",
            SContainerSlotStateChanged(value: SContainerSlotStateChanged) => "s-container-slot-state-changed",
            SCookieResponse(value: SCookieResponse) => "s-cookie-response",
            SCustomClickAction(value: SCustomClickAction) => "s-custom-click-action",
            SCustomPayload(value: SCustomPayload) => "s-custom-payload",
            SDebugSampleSubscription(value: SDebugSampleSubscription) => "s-debug-sample-subscription",
            SDebugSubscriptionRequest(value: SDebugSubscriptionRequest) => "s-debug-subscription-request",
            SEditBook(value: SEditBook) => "s-edit-book",
            SEntityTagQuery(value: SEntityTagQuery) => "s-entity-tag-query",
            SInteract(value: SInteract) => "s-interact",
            SJigsawGenerate(value: SJigsawGenerate) => "s-jigsaw-generate",
            SKeepAlive(value: SKeepAlive) => "s-keep-alive",
            SLockDifficulty(value: SLockDifficulty) => "s-lock-difficulty",
            SMoveVehicle(value: SMoveVehicle) => "s-move-vehicle",
            SPaddleBoat(value: SPaddleBoat) => "s-paddle-boat",
            SPickItemFromBlock(value: SPickItemFromBlock) => "s-pick-item-from-block",
            SPickItemFromEntity(value: SPickItemFromEntity) => "s-pick-item-from-entity",
            SPlayPingRequest(value: SPlayPingRequest) => "s-play-ping-request",
            SPlaceRecipe(value: SPlaceRecipe) => "s-place-recipe",
            SPlayerAbilities(value: SPlayerAbilities) => "s-player-abilities",
            SPlayerAction(value: SPlayerAction) => "s-player-action",
            SPlayerCommand(value: SPlayerCommand) => "s-player-command",
            SSetPlayerGround(value: SSetPlayerGround) => "s-set-player-ground",
            SPlayerInput(value: SPlayerInput) => "s-player-input",
            SPlayerLoaded => "s-player-loaded",
            SPlayerPosition(value: SPlayerPosition) => "s-player-position",
            SPlayerPositionRotation(value: SPlayerPositionRotation) => "s-player-position-rotation",
            SPlayerRotation(value: SPlayerRotation) => "s-player-rotation",
            SPlayerSession(value: SPlayerSession) => "s-player-session",
            SPlayPong(value: SPlayPong) => "s-play-pong",
            SRecipeBookChangeSettings(value: SRecipeBookChangeSettings) => "s-recipe-book-change-settings",
            SRecipeBookSeenRecipe(value: SRecipeBookSeenRecipe) => "s-recipe-book-seen-recipe",
            SRenameItem(value: SRenameItem) => "s-rename-item",
            SPlayResourcePack(value: SPlayResourcePack) => "s-play-resource-pack",
            SSeenAdvancement(value: SSeenAdvancement) => "s-seen-advancement",
            SSelectTrade(value: SSelectTrade) => "s-select-trade",
            SSetBeacon(value: SSetBeacon) => "s-set-beacon",
            SSetCommandBlock(value: SSetCommandBlock) => "s-set-command-block",
            SSetCommandMinecart(value: SSetCommandMinecart) => "s-set-command-minecart",
            SSetCreativeSlot(value: SSetCreativeSlot) => "s-set-creative-slot",
            SSetGameRule(value: SSetGameRule) => "s-set-game-rule",
            SSetHeldItem(value: SSetHeldItem) => "s-set-held-item",
            SSetJigsawBlock(value: SSetJigsawBlock) => "s-set-jigsaw-block",
            SSetStructureBlock(value: SSetStructureBlock) => "s-set-structure-block",
            SSetTestBlock(value: SSetTestBlock) => "s-set-test-block",
            SSpectateEntity(value: SSpectateEntity) => "s-spectate-entity",
            STeleportToEntity(value: STeleportToEntity) => "s-teleport-to-entity",
            STestInstanceBlockAction(value: STestInstanceBlockAction) => "s-test-instance-block-action",
            SUpdateSign(value: SUpdateSign) => "s-update-sign",
            SUseItem(value: SUseItem) => "s-use-item",
            SUseItemOn(value: SUseItemOn) => "s-use-item-on",
            StatusSStatusPingRequest(value: StatusSStatusPingRequest) => "status-s-status-ping-request",
            StatusSStatusRequest => "status-s-status-request",
            Unknown => "unknown",
        }
        ClientboundPacket {
            ConfigCConfigAddResourcePack(value: ConfigCConfigAddResourcePack) => "config-c-config-add-resource-pack",
            ConfigCConfigClearDialog => "config-c-config-clear-dialog",
            ConfigCCodeOfConduct(value: ConfigCCodeOfConduct) => "config-c-code-of-conduct",
            ConfigCConfigDisconnect(value: ConfigCConfigDisconnect) => "config-c-config-disconnect",
            ConfigCCookieRequest(value: ConfigCCookieRequest) => "config-c-cookie-request",
            ConfigCConfigCustomReportDetails(value: ConfigCConfigCustomReportDetails) => "config-c-config-custom-report-details",
            ConfigCFeatureFlags(value: ConfigCFeatureFlags) => "config-c-feature-flags",
            ConfigCFinishConfig => "config-c-finish-config",
            ConfigCKnownPacks(value: ConfigCKnownPacks) => "config-c-known-packs",
            ConfigCConfigPing(value: ConfigCConfigPing) => "config-c-config-ping",
            ConfigCPluginMessage(value: ConfigCPluginMessage) => "config-c-plugin-message",
            ConfigCConfigPostEffects(value: ConfigCConfigPostEffects) => "config-c-config-post-effects",
            ConfigCRegistryData(value: ConfigCRegistryData) => "config-c-registry-data",
            ConfigCConfigRemoveResourcePack(value: ConfigCConfigRemoveResourcePack) => "config-c-config-remove-resource-pack",
            ConfigCConfigResetChat => "config-c-config-reset-chat",
            ConfigCConfigServerLinks(value: ConfigCConfigServerLinks) => "config-c-config-server-links",
            ConfigCConfigShowDialog(value: ConfigCConfigShowDialog) => "config-c-config-show-dialog",
            ConfigCStoreCookie(value: ConfigCStoreCookie) => "config-c-store-cookie",
            ConfigCTransfer(value: ConfigCTransfer) => "config-c-transfer",
            ConfigCUpdateTags(value: ConfigCUpdateTags) => "config-c-update-tags",
            LoginCLoginCookieRequest(value: LoginCLoginCookieRequest) => "login-c-login-cookie-request",
            LoginCLoginDisconnect(value: LoginCLoginDisconnect) => "login-c-login-disconnect",
            LoginCLoginPluginRequest(value: LoginCLoginPluginRequest) => "login-c-login-plugin-request",
            LoginCSetCompression(value: LoginCSetCompression) => "login-c-set-compression",
            CAcknowledgeBlockChange(value: CAcknowledgeBlockChange) => "c-acknowledge-block-change",
            CActionBar(value: CActionBar) => "c-action-bar",
            CAddResourcePack(value: CAddResourcePack) => "c-add-resource-pack",
            CAwardStats(value: CAwardStats) => "c-award-stats",
            CSetBlockDestroyStage(value: CSetBlockDestroyStage) => "c-set-block-destroy-stage",
            CBlockEntityData(value: CBlockEntityData) => "c-block-entity-data",
            CBlockEvent(value: CBlockEvent) => "c-block-event",
            CBlockUpdate(value: CBlockUpdate) => "c-block-update",
            CBossEvent(value: CBossEvent) => "c-boss-event",
            CBundleDelimiter => "c-bundle-delimiter",
            CCenterChunk(value: CCenterChunk) => "c-center-chunk",
            CChangeDifficulty(value: CChangeDifficulty) => "c-change-difficulty",
            CChunkBatchEnd(value: CChunkBatchEnd) => "c-chunk-batch-end",
            CChunkBatchStart => "c-chunk-batch-start",
            CChunksBiomes(value: CChunksBiomes) => "c-chunks-biomes",
            CPlayClearDialog => "c-play-clear-dialog",
            CClearTitle(value: CClearTitle) => "c-clear-title",
            CCloseContainer(value: CCloseContainer) => "c-close-container",
            CCombatDeath(value: CCombatDeath) => "c-combat-death",
            CCombatEnter => "c-combat-enter",
            CCombatEnd(value: CCombatEnd) => "c-combat-end",
            CCommandSuggestions(value: CCommandSuggestions) => "c-command-suggestions",
            CCommands(value: CCommands) => "c-commands",
            CPlayCookieRequest(value: CPlayCookieRequest) => "c-play-cookie-request",
            CCustomChatCompletions(value: CCustomChatCompletions) => "c-custom-chat-completions",
            CCustomPayload(value: CCustomPayload) => "c-custom-payload",
            CPlayCustomReportDetails(value: CPlayCustomReportDetails) => "c-play-custom-report-details",
            CDamageEvent(value: CDamageEvent) => "c-damage-event",
            CDebugBlockValue(value: CDebugBlockValue) => "c-debug-block-value",
            CDebugChunkValue(value: CDebugChunkValue) => "c-debug-chunk-value",
            CDebugEntityValue(value: CDebugEntityValue) => "c-debug-entity-value",
            CDebugEvent(value: CDebugEvent) => "c-debug-event",
            CDebugSample(value: CDebugSample) => "c-debug-sample",
            CDeleteChat(value: CDeleteChat) => "c-delete-chat",
            CPlayDisconnect(value: CPlayDisconnect) => "c-play-disconnect",
            CDisguisedChatMessage(value: CDisguisedChatMessage) => "c-disguised-chat-message",
            CDisplayObjective(value: CDisplayObjective) => "c-display-objective",
            CEntityAnimation(value: CEntityAnimation) => "c-entity-animation",
            CSetEntityMetadata(value: CSetEntityMetadata) => "c-set-entity-metadata",
            CEntitySoundEffect(value: CEntitySoundEffect) => "c-entity-sound-effect",
            CEntityStatus(value: CEntityStatus) => "c-entity-status",
            CEntityVelocity(value: CEntityVelocity) => "c-entity-velocity",
            CExplosion(value: CExplosion) => "c-explosion",
            CGameEvent(value: CGameEvent) => "c-game-event",
            CGameRuleValues(value: CGameRuleValues) => "c-game-rule-values",
            CGameTestHighlightPos(value: CGameTestHighlightPos) => "c-game-test-highlight-pos",
            CHeadRot(value: CHeadRot) => "c-head-rot",
            CHurtAnimation(value: CHurtAnimation) => "c-hurt-animation",
            CInitializeWorldBorder(value: CInitializeWorldBorder) => "c-initialize-world-border",
            CItemCooldown(value: CItemCooldown) => "c-item-cooldown",
            CKeepAlive(value: CKeepAlive) => "c-keep-alive",
            CLevelEvent(value: CLevelEvent) => "c-level-event",
            CLightUpdate(value: CLightUpdate) => "c-light-update",
            CLogin(value: CLogin) => "c-login",
            CLowDiskSpaceWarning => "c-low-disk-space-warning",
            CMapItemData(value: CMapItemData) => "c-map-item-data",
            CMerchantOffers(value: CMerchantOffers) => "c-merchant-offers",
            CMoveMinecartAlongTrack(value: CMoveMinecartAlongTrack) => "c-move-minecart-along-track",
            CMoveVehicle(value: CMoveVehicle) => "c-move-vehicle",
            CMultiBlockUpdate(value: CMultiBlockUpdate) => "c-multi-block-update",
            COpenBook(value: COpenBook) => "c-open-book",
            COpenMountScreen(value: COpenMountScreen) => "c-open-mount-screen",
            COpenScreen(value: COpenScreen) => "c-open-screen",
            COpenSignEditor(value: COpenSignEditor) => "c-open-sign-editor",
            CParticle(value: CParticle) => "c-particle",
            CPlayPing(value: CPlayPing) => "c-play-ping",
            CPingResponse(value: CPingResponse) => "c-ping-response",
            CPlaceGhostRecipe(value: CPlaceGhostRecipe) => "c-place-ghost-recipe",
            CPlayerAbilities(value: CPlayerAbilities) => "c-player-abilities",
            CPlayerChatMessage(value: CPlayerChatMessage) => "c-player-chat-message",
            CPlayerInfoUpdate(value: CPlayerInfoUpdate) => "c-player-info-update",
            CPlayerLookAt(value: CPlayerLookAt) => "c-player-look-at",
            CPlayerPosition(value: CPlayerPosition) => "c-player-position",
            CRemovePlayerInfo(value: CRemovePlayerInfo) => "c-remove-player-info",
            CPlayerRotation(value: CPlayerRotation) => "c-player-rotation",
            CPlayerSpawnPosition(value: CPlayerSpawnPosition) => "c-player-spawn-position",
            CPostEffects(value: CPostEffects) => "c-post-effects",
            CProjectilePower(value: CProjectilePower) => "c-projectile-power",
            CRecipeBookAdd(value: CRecipeBookAdd) => "c-recipe-book-add",
            CRecipeBookRemove(value: CRecipeBookRemove) => "c-recipe-book-remove",
            CRecipeBookSettings(value: CRecipeBookSettings) => "c-recipe-book-settings",
            CRemoveEntities(value: CRemoveEntities) => "c-remove-entities",
            CRemoveMobEffect(value: CRemoveMobEffect) => "c-remove-mob-effect",
            CRemoveResourcePack(value: CRemoveResourcePack) => "c-remove-resource-pack",
            CResetScore(value: CResetScore) => "c-reset-score",
            CRespawn(value: CRespawn) => "c-respawn",
            CSelectAdvancementsTab(value: CSelectAdvancementsTab) => "c-select-advancements-tab",
            CServerData(value: CServerData) => "c-server-data",
            CPlayServerLinks(value: CPlayServerLinks) => "c-play-server-links",
            CSetBorderCenter(value: CSetBorderCenter) => "c-set-border-center",
            CSetBorderLerpSize(value: CSetBorderLerpSize) => "c-set-border-lerp-size",
            CSetBorderSize(value: CSetBorderSize) => "c-set-border-size",
            CSetBorderWarningDelay(value: CSetBorderWarningDelay) => "c-set-border-warning-delay",
            CSetBorderWarningDistance(value: CSetBorderWarningDistance) => "c-set-border-warning-distance",
            CSetCamera(value: CSetCamera) => "c-set-camera",
            CSetChunkCacheRadius(value: CSetChunkCacheRadius) => "c-set-chunk-cache-radius",
            CSetContainerContent(value: CSetContainerContent) => "c-set-container-content",
            CSetContainerProperty(value: CSetContainerProperty) => "c-set-container-property",
            CSetContainerSlot(value: CSetContainerSlot) => "c-set-container-slot",
            CSetCursorItem(value: CSetCursorItem) => "c-set-cursor-item",
            CSetEntityLink(value: CSetEntityLink) => "c-set-entity-link",
            CSetEquipment(value: CSetEquipment) => "c-set-equipment",
            CSetExperience(value: CSetExperience) => "c-set-experience",
            CSetHealth(value: CSetHealth) => "c-set-health",
            CSetPassengers(value: CSetPassengers) => "c-set-passengers",
            CSetPlayerInventory(value: CSetPlayerInventory) => "c-set-player-inventory",
            CSetPlayerTeam(value: CSetPlayerTeam) => "c-set-player-team",
            CSetSimulationDistance(value: CSetSimulationDistance) => "c-set-simulation-distance",
            CUpdateTime(value: CUpdateTime) => "c-update-time",
            CTitleText(value: CTitleText) => "c-title-text",
            CTitleAnimation(value: CTitleAnimation) => "c-title-animation",
            CPlayShowDialog(value: CPlayShowDialog) => "c-play-show-dialog",
            CSoundEffect(value: CSoundEffect) => "c-sound-effect",
            CSpawnEntity(value: CSpawnEntity) => "c-spawn-entity",
            CStartConfiguration => "c-start-configuration",
            CStopSound(value: CStopSound) => "c-stop-sound",
            CStoreCookie(value: CStoreCookie) => "c-store-cookie",
            CSubtitle(value: CSubtitle) => "c-subtitle",
            CTabList(value: CTabList) => "c-tab-list",
            CTagQueryResponse(value: CTagQueryResponse) => "c-tag-query-response",
            CTakeItemEntity(value: CTakeItemEntity) => "c-take-item-entity",
            CTeleportEntity(value: CTeleportEntity) => "c-teleport-entity",
            CTestInstanceBlockStatus(value: CTestInstanceBlockStatus) => "c-test-instance-block-status",
            CTickingState(value: CTickingState) => "c-ticking-state",
            CTickingStep(value: CTickingStep) => "c-ticking-step",
            CTransfer(value: CTransfer) => "c-transfer",
            CUnloadChunk(value: CUnloadChunk) => "c-unload-chunk",
            CUpdateAdvancements(value: CUpdateAdvancements) => "c-update-advancements",
            CUpdateAttributes(value: CUpdateAttributes) => "c-update-attributes",
            CUpdateEntityPos(value: CUpdateEntityPos) => "c-update-entity-pos",
            CUpdateEntityPosRot(value: CUpdateEntityPosRot) => "c-update-entity-pos-rot",
            CUpdateEntityRot(value: CUpdateEntityRot) => "c-update-entity-rot",
            CUpdateMobEffect(value: CUpdateMobEffect) => "c-update-mob-effect",
            CUpdateObjectives(value: CUpdateObjectives) => "c-update-objectives",
            CUpdateRecipes(value: CUpdateRecipes) => "c-update-recipes",
            CUpdateScore(value: CUpdateScore) => "c-update-score",
            CWaypoint(value: CWaypoint) => "c-waypoint",
            CWorldEvent(value: CWorldEvent) => "c-world-event",
            StatusCPingResponse(value: StatusCPingResponse) => "status-c-ping-response",
            StatusCStatusResponse(value: StatusCStatusResponse) => "status-c-status-response",
            Unknown => "unknown",
        }
    }
}
