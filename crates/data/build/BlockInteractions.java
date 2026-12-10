import java.io.BufferedWriter;
import java.io.IOException;
import java.io.InputStream;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassModel;
import java.lang.classfile.CodeElement;
import java.lang.classfile.MethodModel;
import java.lang.classfile.instruction.ConstantInstruction;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.reflect.Field;
import java.lang.reflect.Proxy;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.Holder;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.inventory.ClickAction;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.projectile.Projectile;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.item.BannerItem;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.BucketItem;
import net.minecraft.world.item.FoodOnAStickItem;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.item.HoneycombItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.MapItem;
import net.minecraft.world.item.SolidBucketItem;
import net.minecraft.world.item.SignApplicator;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.StandingAndWallBlockItem;
import net.minecraft.world.item.context.BlockPlaceContext;
import net.minecraft.world.item.context.UseOnContext;
import java.util.function.BiConsumer;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.Explosion;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LevelAccessor;
import net.minecraft.world.level.LevelReader;
import net.minecraft.core.cauldron.CauldronInteraction;
import net.minecraft.core.cauldron.CauldronInteractions;
import net.minecraft.world.level.block.AbstractCauldronBlock;
import net.minecraft.world.level.block.BarrelBlock;
import net.minecraft.world.level.block.BeaconBeamBlock;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.ChestBlock;
import net.minecraft.world.level.block.DoorBlock;
import net.minecraft.world.level.block.DropExperienceBlock;
import net.minecraft.world.level.block.DropExperienceEntityBlock;
import net.minecraft.world.level.block.RedStoneOreBlock;
import net.minecraft.world.level.block.EnderChestBlock;
import net.minecraft.world.level.block.FenceGateBlock;
import net.minecraft.world.level.block.GrowingPlantHeadBlock;
import net.minecraft.world.level.block.GameMasterBlock;
import net.minecraft.world.level.block.InfestedBlock;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import net.minecraft.world.level.block.SupportType;
import net.minecraft.world.level.block.TrapDoorBlock;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.BlockSetType;
import net.minecraft.world.level.block.state.properties.WoodType;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.util.valueproviders.ConstantInt;
import net.minecraft.util.valueproviders.IntProvider;
import net.minecraft.util.valueproviders.UniformInt;
import net.minecraft.world.level.storage.loot.LootParams;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.world.phys.BlockHitResult;

public class BlockInteractions {
    static final Class<?>[] SPAWN_AFTER_BREAK = {BlockState.class, ServerLevel.class, BlockPos.class, ItemStack.class, boolean.class, Entity.class};
    static final Object[][] BLOCK_HOOKS = {
        {"getStateForPlacement", new Class<?>[] {BlockPlaceContext.class}},
        {"canBeReplaced", new Class<?>[] {BlockState.class, BlockPlaceContext.class}},
        {"useWithoutItem", new Class<?>[] {BlockState.class, Level.class, BlockPos.class, Player.class, BlockHitResult.class}},
        {"useItemOn", new Class<?>[] {ItemStack.class, BlockState.class, Level.class, BlockPos.class, Player.class, InteractionHand.class, BlockHitResult.class}},
        {"playerWillDestroy", new Class<?>[] {Level.class, BlockPos.class, BlockState.class, Player.class}},
        {"attack", new Class<?>[] {BlockState.class, Level.class, BlockPos.class, Player.class}},
        {"getDestroyProgress", new Class<?>[] {BlockState.class, Player.class, BlockGetter.class, BlockPos.class}},
        {"setPlacedBy", new Class<?>[] {Level.class, BlockPos.class, BlockState.class, LivingEntity.class, ItemStack.class}},
        {"canSurvive", new Class<?>[] {BlockState.class, LevelReader.class, BlockPos.class}},
        {"getCloneItemStack", new Class<?>[] {LevelReader.class, BlockPos.class, BlockState.class, boolean.class}},
        {"playerDestroy", new Class<?>[] {ServerLevel.class, ServerPlayer.class, BlockPos.class, BlockState.class, BlockEntity.class, ItemStack.class}},
        {"destroy", new Class<?>[] {LevelAccessor.class, BlockPos.class, BlockState.class}},
        {"getDrops", new Class<?>[] {BlockState.class, LootParams.Builder.class}},
        {"spawnAfterBreak", SPAWN_AFTER_BREAK},
    };
    static final Class<?>[] PROJECTILE_HIT = {Level.class, BlockState.class, BlockHitResult.class, Projectile.class};
    static final Object[][] EXPLOSION_HOOKS = {
        {"onExplosionHit", new Class<?>[] {BlockState.class, ServerLevel.class, BlockPos.class, Explosion.class, BiConsumer.class}},
        {"wasExploded", new Class<?>[] {ServerLevel.class, BlockPos.class, Explosion.class}},
        {"dropFromExplosion", new Class<?>[] {Explosion.class}},
    };
    static final Object[][] ITEM_HOOKS = {
        {"use", new Class<?>[] {Level.class, Player.class, InteractionHand.class}},
        {"useOn", new Class<?>[] {UseOnContext.class}},
        {"getUseDuration", new Class<?>[] {ItemStack.class, LivingEntity.class}},
    };

    static String declaringClass(Class<?> type, String name, Class<?>[] parameters) {
        for (Class<?> current = type; current != null; current = current.getSuperclass()) {
            try {
                current.getDeclaredMethod(name, parameters);
                return current.getSimpleName();
            } catch (NoSuchMethodException missing) {
            }
        }
        throw new IllegalStateException(type + " has no " + name);
    }

    static LevelReader cloneLevel() {
        RegistryAccess registries = RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY);
        return (LevelReader) Proxy.newProxyInstance(
            BlockInteractions.class.getClassLoader(),
            new Class<?>[] {LevelReader.class},
            (proxy, method, arguments) -> {
                if (method.getName().equals("registryAccess")) {
                    return registries;
                }
                if (method.getName().equals("getBlockEntity") && arguments.length == 1) {
                    return null;
                }
                throw new UnsupportedOperationException(method.getName());
            });
    }

    static Object field(Object owner, Class<?> type, String name) throws ReflectiveOperationException {
        Field field = type.getDeclaredField(name);
        field.setAccessible(true);
        return field.get(owner);
    }

    static int sound(SoundEvent event) {
        return BuiltInRegistries.SOUND_EVENT.getId(event);
    }

    static int openers(BlockSetType type) {
        return (type.canOpenByHand() ? 1 : 0) | (type.canOpenByWindCharge() ? 2 : 0);
    }

    static int[] openSounds(Block block) throws ReflectiveOperationException {
        if (block instanceof DoorBlock door) {
            BlockSetType type = door.type();
            return new int[] {sound(type.doorOpen()), sound(type.doorClose()), openers(type)};
        }
        if (block instanceof TrapDoorBlock) {
            BlockSetType type = (BlockSetType) field(block, TrapDoorBlock.class, "type");
            return new int[] {sound(type.trapdoorOpen()), sound(type.trapdoorClose()), openers(type)};
        }
        if (block instanceof FenceGateBlock) {
            WoodType type = (WoodType) field(block, FenceGateBlock.class, "type");
            return new int[] {sound(type.fenceGateOpen()), sound(type.fenceGateClose()), 3};
        }
        if (block instanceof ChestBlock chest) {
            return new int[] {sound(chest.getOpenChestSound()), sound(chest.getCloseChestSound()), 1};
        }
        if (block instanceof BarrelBlock) {
            return new int[] {sound(SoundEvents.BARREL_OPEN), sound(SoundEvents.BARREL_CLOSE), 1};
        }
        if (block instanceof EnderChestBlock) {
            return new int[] {sound(SoundEvents.ENDER_CHEST_OPEN), sound(SoundEvents.ENDER_CHEST_CLOSE), 1};
        }
        if (block instanceof ShulkerBoxBlock) {
            return new int[] {sound(SoundEvents.SHULKER_BOX_OPEN), sound(SoundEvents.SHULKER_BOX_CLOSE), 1};
        }
        return new int[] {-1, -1, 0};
    }

    static Class<?> declaringType(Class<?> type, String name, Class<?>[] parameters) {
        for (Class<?> current = type; current != null; current = current.getSuperclass()) {
            try {
                current.getDeclaredMethod(name, parameters);
                return current;
            } catch (NoSuchMethodException missing) {
            }
        }
        throw new IllegalStateException(type + " has no " + name);
    }

    static IntProvider inlineExperience(Class<?> owner) throws IOException {
        byte[] bytes;
        try (InputStream in = owner.getResourceAsStream(owner.getSimpleName() + ".class")) {
            bytes = in.readAllBytes();
        }
        ClassModel model = ClassFile.of().parse(bytes);
        for (MethodModel method : model.methods()) {
            if (!method.methodName().equalsString("spawnAfterBreak")) {
                continue;
            }
            Integer previous = null;
            Integer last = null;
            for (CodeElement element : method.code().orElseThrow()) {
                if (element instanceof ConstantInstruction constant && constant.constantValue() instanceof Integer value) {
                    previous = last;
                    last = value;
                } else if (element instanceof InvokeInstruction invoke && invoke.name().equalsString("of")) {
                    String provider = invoke.owner().asInternalName();
                    if (provider.equals("net/minecraft/util/valueproviders/ConstantInt")) {
                        return ConstantInt.of(last);
                    }
                    if (provider.equals("net/minecraft/util/valueproviders/UniformInt")) {
                        return UniformInt.of(previous, last);
                    }
                }
            }
        }
        return null;
    }

    static String experience(Block block) throws ReflectiveOperationException, IOException {
        IntProvider range = null;
        if (block instanceof DropExperienceBlock) {
            range = (IntProvider) field(block, DropExperienceBlock.class, "xpRange");
        } else if (block instanceof DropExperienceEntityBlock) {
            range = (IntProvider) field(block, DropExperienceEntityBlock.class, "xpRange");
        } else if (block instanceof RedStoneOreBlock) {
            Class<?> owner = declaringType(block.getClass(), "spawnAfterBreak", SPAWN_AFTER_BREAK);
            range = inlineExperience(owner);
        }
        if (range == null) {
            return "[]";
        }
        if (range instanceof ConstantInt constant) {
            return "[\"constant\"," + constant.value() + "," + constant.value() + "]";
        }
        if (range instanceof UniformInt uniform) {
            return "[\"uniform\"," + uniform.minInclusive() + "," + uniform.maxInclusive() + "]";
        }
        throw new IllegalStateException(block + " drops experience from " + range);
    }

    static String cauldron(Block block) throws ReflectiveOperationException {
        if (!(block instanceof AbstractCauldronBlock)) {
            return "";
        }
        Object dispatcher = field(block, AbstractCauldronBlock.class, "interactions");
        for (Field candidate : CauldronInteractions.class.getFields()) {
            if (candidate.getType() == CauldronInteraction.Dispatcher.class && candidate.get(null) == dispatcher) {
                return candidate.getName();
            }
        }
        throw new IllegalStateException(block + " uses a cauldron dispatcher that CauldronInteractions doesn't name");
    }

    static int supportMask(BlockState state, SupportType type) {
        int mask = 0;
        for (Direction direction : Direction.values()) {
            if (state.isFaceSturdy(EmptyBlockGetter.INSTANCE, BlockPos.ZERO, direction, type)) {
                mask |= 1 << direction.ordinal();
            }
        }
        return mask;
    }

    static int fluid(FluidState fluid) {
        if (fluid.isEmpty()) {
            return 0;
        }
        int bits = fluid.getAmount();
        if (fluid.getType() == Fluids.WATER) {
            bits |= 16;
        }
        if (fluid.getType() == Fluids.LAVA) {
            bits |= 32;
        }
        if (fluid.isSource()) {
            bits |= 64;
        }
        return bits;
    }

    public static void main(String[] args) throws IOException, ReflectiveOperationException {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Field components = Holder.Reference.class.getDeclaredField("components");
        components.setAccessible(true);
        for (Item item : BuiltInRegistries.ITEM) {
            Holder.Reference<Item> holder = item.builtInRegistryHolder();
            if (components.get(holder) == null) {
                holder.bindComponents(DataComponentMap.EMPTY);
            }
        }
        LevelReader cloneLevel = cloneLevel();
        StringBuilder blocks = new StringBuilder();
        for (int id = 0; id < BuiltInRegistries.BLOCK.size(); id++) {
            Block block = BuiltInRegistries.BLOCK.byId(id);
            BlockState state = block.defaultBlockState();
            if (id > 0) {
                blocks.append(',');
            }
            blocks.append('[').append(Float.floatToRawIntBits(block.defaultDestroyTime()));
            blocks.append(',').append(state.requiresCorrectToolForDrops());
            blocks.append(',').append(state.canBeReplaced());
            blocks.append(',').append(BuiltInRegistries.ITEM.getId(block.asItem()));
            blocks.append(',').append(block instanceof GameMasterBlock);
            blocks.append(',').append(block.isEnabled(FeatureFlags.DEFAULT_FLAGS));
            for (int value : openSounds(block)) {
                blocks.append(',').append(value);
            }
            for (Object[] hook : BLOCK_HOOKS) {
                blocks.append(",\"").append(declaringClass(block.getClass(), (String) hook[0], (Class<?>[]) hook[1])).append('"');
            }
            blocks.append(",\"").append(block.getLootTable().map(key -> key.identifier().toString()).orElse("")).append('"');
            blocks.append(',').append(experience(block));
            blocks.append(',').append(block instanceof BeaconBeamBlock);
            blocks.append(",\"").append(cauldron(block)).append('"');
            blocks.append(',').append(Float.floatToRawIntBits(block.getExplosionResistance()));
            for (Object[] hook : EXPLOSION_HOOKS) {
                blocks.append(",\"").append(declaringClass(block.getClass(), (String) hook[0], (Class<?>[]) hook[1])).append('"');
            }
            blocks.append(",\"").append(declaringClass(block.getClass(), "onProjectileHit", PROJECTILE_HIT)).append('"');
            blocks.append(',').append(BuiltInRegistries.ITEM.getId(state.getCloneItemStack(cloneLevel, BlockPos.ZERO, false).getItem()));
            blocks.append(']');
        }
        StringBuilder states = new StringBuilder();
        for (int id = 0; id < Block.BLOCK_STATE_REGISTRY.size(); id++) {
            BlockState state = Block.BLOCK_STATE_REGISTRY.byId(id);
            if (id > 0) {
                states.append(',');
            }
            states.append('[').append(supportMask(state, SupportType.CENTER));
            states.append(',').append(supportMask(state, SupportType.RIGID));
            states.append(',').append(fluid(state.getFluidState()));
            states.append(']');
        }
        StringBuilder items = new StringBuilder();
        for (int id = 0; id < BuiltInRegistries.ITEM.size(); id++) {
            Item item = BuiltInRegistries.ITEM.byId(id);
            if (id > 0) {
                items.append(',');
            }
            items.append("[\"").append(item.getClass().getSimpleName()).append('"');
            int block = item instanceof BlockItem blockItem ? BuiltInRegistries.BLOCK.getId(blockItem.getBlock()) : -1;
            items.append(',').append(block);
            int wall = -1;
            int attachment = -1;
            if (item instanceof StandingAndWallBlockItem standing) {
                wall = BuiltInRegistries.BLOCK.getId((Block) field(standing, StandingAndWallBlockItem.class, "wallBlock"));
                attachment = ((Direction) field(standing, StandingAndWallBlockItem.class, "attachmentDirection")).ordinal();
            }
            items.append(',').append(wall).append(',').append(attachment);
            items.append(',').append(item.isEnabled(FeatureFlags.DEFAULT_FLAGS));
            items.append(',').append(item instanceof BucketItem bucket && bucket.getContent() != Fluids.EMPTY);
            for (Object[] hook : ITEM_HOOKS) {
                items.append(",\"").append(declaringClass(item.getClass(), (String) hook[0], (Class<?>[]) hook[1])).append('"');
            }
            String durationClass = declaringClass(item.getClass(), "getUseDuration", new Class<?>[] {ItemStack.class, LivingEntity.class});
            boolean fixed = !durationClass.equals("Item") && !durationClass.equals("InstrumentItem");
            items.append(',').append(fixed ? item.getUseDuration(ItemStack.EMPTY, null) : -1);
            String cleaning = Items.BANNER.asList().contains(item) ? "Banner" : Items.DYED_SHULKER_BOX.asList().contains(item) ? "ShulkerBox" : "None";
            items.append(",\"").append(cleaning).append('"');
            int steered = -1;
            int steerDamage = 0;
            if (item instanceof FoodOnAStickItem<?> stick) {
                steered = BuiltInRegistries.ENTITY_TYPE.getId((EntityType<?>) field(stick, FoodOnAStickItem.class, "canInteractWith"));
                steerDamage = (Integer) field(stick, FoodOnAStickItem.class, "consumeItemDamage");
            }
            items.append(',').append(steered).append(',').append(steerDamage);
            int placeSound = item instanceof SolidBucketItem solid ? sound(((Holder<SoundEvent>) field(solid, SolidBucketItem.class, "placeSound")).value()) : -1;
            items.append(',').append(placeSound);
            items.append(",\"").append(declaringClass(item.getClass(), "getName", new Class<?>[] {ItemStack.class})).append('"');
            items.append(",\"").append(item.getDescriptionId()).append('"');
            items.append(",\"").append(declaringClass(item.getClass(), "onDestroyed", new Class<?>[] {ItemEntity.class})).append('"');
            items.append(",\"").append(declaringClass(item.getClass(), "overrideStackedOnOther", new Class<?>[] {ItemStack.class, Slot.class, ClickAction.class, Player.class})).append('"');
            items.append(',').append(item instanceof SignApplicator);
            items.append(',').append(item instanceof MapItem);
            items.append(',').append(item instanceof BannerItem);
            items.append(']');
        }
        StringBuilder waxed = new StringBuilder();
        HoneycombItem.WAXABLES.get().forEach((unwaxed, waxedBlock) -> {
            if (!waxed.isEmpty()) {
                waxed.append(',');
            }
            waxed.append('[').append(BuiltInRegistries.BLOCK.getId(unwaxed)).append(',').append(BuiltInRegistries.BLOCK.getId(waxedBlock)).append(']');
        });
        StringBuilder plantHeads = new StringBuilder();
        StringBuilder infested = new StringBuilder();
        for (int id = 0; id < BuiltInRegistries.BLOCK.size(); id++) {
            Block block = BuiltInRegistries.BLOCK.byId(id);
            if (block instanceof GrowingPlantHeadBlock) {
                plantHeads.append(plantHeads.isEmpty() ? "" : ",").append(id);
            }
            if (block instanceof InfestedBlock infestedBlock) {
                infested.append(infested.isEmpty() ? "" : ",");
                infested.append('[').append(BuiltInRegistries.BLOCK.getId(infestedBlock.getHostBlock())).append(',').append(id).append(']');
            }
        }
        try (BufferedWriter out = Files.newBufferedWriter(Path.of(args[0]), StandardCharsets.UTF_8)) {
            out.write("{\"blocks\":[");
            out.write(blocks.toString());
            out.write("],\"states\":[");
            out.write(states.toString());
            out.write("],\"items\":[");
            out.write(items.toString());
            out.write("],\"waxed\":[");
            out.write(waxed.toString());
            out.write("],\"plant_heads\":[");
            out.write(plantHeads.toString());
            out.write("],\"infested\":[");
            out.write(infested.toString());
            out.write("]}");
        }
    }
}
