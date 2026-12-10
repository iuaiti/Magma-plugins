import io.netty.buffer.Unpooled;
import java.io.BufferedOutputStream;
import java.io.PrintStream;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.List;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.component.DataComponentInitializers;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.ReloadableServerRegistries;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagLoader;
import net.minecraft.util.RandomSource;
import net.minecraft.world.RandomSequences;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.enchantment.Enchantment;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.level.storage.loot.LootContext;
import net.minecraft.world.level.storage.loot.LootParams;
import net.minecraft.world.level.storage.loot.LootTable;
import net.minecraft.world.level.storage.loot.parameters.LootContextParamSets;
import net.minecraft.world.level.storage.loot.parameters.LootContextParams;
import net.minecraft.world.phys.Vec3;
import sun.misc.Unsafe;

public class LootParity {
    static final long WORLD_SEED = 1_234_567L;
    static final int LOADED_BELOW = 100;
    static final int STATES_PER_BLOCK = 3;
    static final int ROLLS = 2;
    static final int NEXT_BOUND = 1_000_000;
    static final String[][] TOOLS = {
        {"minecraft:air", "", "0"},
        {"minecraft:diamond_pickaxe", "", "0"},
        {"minecraft:diamond_pickaxe", "minecraft:fortune", "3"},
        {"minecraft:diamond_pickaxe", "minecraft:silk_touch", "1"},
        {"minecraft:shears", "", "0"},
        {"minecraft:shears", "minecraft:fortune", "1"},
        {"minecraft:golden_hoe", "minecraft:fortune", "2"},
        {"minecraft:stick", "minecraft:fortune", "7"},
    };
    static final Object[][] CONTEXTS = {
        {0, null, true, true, 64.5},
        {1, null, true, true, 64.5},
        {2, null, true, true, 64.5},
        {3, null, true, false, 64.5},
        {4, null, true, true, 64.5},
        {5, 3.5F, false, true, 64.5},
        {6, 1.0F, true, false, 64.5},
        {7, 6.0F, false, true, 99.5},
        {0, 3.5F, false, false, 64.5},
        {2, null, false, true, 64.5},
    };

    static class ShellLevel extends ServerLevel {
        BlockState partner;

        ShellLevel() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public boolean isLoaded(BlockPos pos) {
            return pos.getY() < LOADED_BELOW;
        }

        @Override
        public BlockState getBlockState(BlockPos pos) {
            return this.partner;
        }

        @Override
        public FeatureFlagSet enabledFeatures() {
            return FeatureFlags.DEFAULT_FLAGS;
        }
    }

    static BlockState partner(BlockState state) {
        for (Property<?> property : state.getProperties()) {
            if (property.getName().equals("half")) {
                return state.cycle(property);
            }
        }
        return Blocks.AIR.defaultBlockState();
    }

    static String hex(ItemStack stack, RegistryAccess registries) {
        RegistryFriendlyByteBuf buf = new RegistryFriendlyByteBuf(Unpooled.buffer(), registries);
        ItemStack.OPTIONAL_STREAM_CODEC.encode(buf, stack);
        byte[] bytes = new byte[buf.readableBytes()];
        buf.readBytes(bytes);
        return HexFormat.of().formatHex(bytes);
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        PrintStream out = new PrintStream(new BufferedOutputStream(System.out, 1 << 16), false);
        Field theUnsafe = Unsafe.class.getDeclaredField("theUnsafe");
        theUnsafe.setAccessible(true);
        Unsafe unsafe = (Unsafe) theUnsafe.get(null);
        MultiPackResourceManager resources = new MultiPackResourceManager(PackType.SERVER_DATA, List.of(ServerPacksSource.createVanillaPackSource().fullResources()));
        LayeredRegistryAccess<RegistryLayer> layers = RegistryLayer.createRegistryAccess();
        List<Registry.PendingTags<?>> staticTags = TagLoader.loadTagsForExistingRegistries(resources, layers.getLayer(RegistryLayer.STATIC));
        List<HolderLookup.RegistryLookup<?>> lookups = TagLoader.buildUpdatedLookups(layers.getAccessForLoading(RegistryLayer.WORLD), staticTags);
        RegistryAccess.Frozen world = RegistryDataLoader.load(resources, lookups, RegistryDataLoader.WORLD_REGISTRIES, Runnable::run).join();
        staticTags.forEach(Registry.PendingTags::apply);
        layers = layers.replaceFrom(RegistryLayer.WORLD, world);
        ReloadableServerRegistries.LoadResult loaded = ReloadableServerRegistries.reload(layers, List.of(), resources, Runnable::run).join();
        HolderLookup.Provider lookup = loaded.lookupWithUpdatedTags();
        BuiltInRegistries.DATA_COMPONENT_INITIALIZERS.build(lookup).forEach(DataComponentInitializers.PendingComponents::apply);
        RegistryAccess registries = loaded.layers().compositeAccess();
        ReloadableServerRegistries.Holder tables = new ReloadableServerRegistries.Holder(lookup);
        HolderGetter<Enchantment> enchantments = lookup.lookupOrThrow(Registries.ENCHANTMENT);
        List<ItemStack> tools = new ArrayList<>();
        for (String[] tool : TOOLS) {
            Item item = BuiltInRegistries.ITEM.getValue(Identifier.parse(tool[0]));
            ItemStack stack = tool[0].equals("minecraft:air") ? ItemStack.EMPTY : new ItemStack(item);
            if (!tool[1].isEmpty()) {
                Holder<Enchantment> enchantment = enchantments.getOrThrow(ResourceKey.create(Registries.ENCHANTMENT, Identifier.parse(tool[1])));
                stack.enchant(enchantment, Integer.parseInt(tool[2]));
            }
            tools.add(stack);
        }
        ShellLevel level = (ShellLevel) unsafe.allocateInstance(ShellLevel.class);
        ItemEntity breaker = (ItemEntity) unsafe.allocateInstance(ItemEntity.class);
        Constructor<LootContext> contexts = LootContext.class.getDeclaredConstructor(LootParams.class, RandomSource.class, HolderGetter.Provider.class);
        contexts.setAccessible(true);
        Field sequenceField = LootTable.class.getDeclaredField("randomSequence");
        sequenceField.setAccessible(true);
        RandomSequences sequences = new RandomSequences();
        for (Block block : BuiltInRegistries.BLOCK) {
            if (block.getLootTable().isEmpty()) {
                continue;
            }
            String name = BuiltInRegistries.BLOCK.getKey(block).toString();
            LootTable table = tables.getLootTable(block.getLootTable().get());
            @SuppressWarnings("unchecked")
            Identifier sequence = ((java.util.Optional<Identifier>) sequenceField.get(table)).orElseThrow();
            List<BlockState> states = block.getStateDefinition().getPossibleStates();
            List<Integer> picked = new ArrayList<>();
            for (int i = 0; i < STATES_PER_BLOCK; i++) {
                int index = i * (states.size() - 1) / Math.max(1, STATES_PER_BLOCK - 1);
                if (!picked.contains(index)) {
                    picked.add(index);
                }
            }
            for (int index : picked) {
                BlockState state = states.get(index);
                for (int c = 0; c < CONTEXTS.length; c++) {
                    Object[] context = CONTEXTS[c];
                    level.partner = (Boolean) context[3] ? partner(state) : Blocks.AIR.defaultBlockState();
                    LootParams.Builder builder = new LootParams.Builder(level)
                        .withParameter(LootContextParams.BLOCK_STATE, state)
                        .withParameter(LootContextParams.ORIGIN, new Vec3(10.5, (Double) context[4], -20.5))
                        .withParameter(LootContextParams.TOOL, tools.get((Integer) context[0]))
                        .withOptionalParameter(LootContextParams.THIS_ENTITY, (Boolean) context[2] ? breaker : null)
                        .withOptionalParameter(LootContextParams.EXPLOSION_RADIUS, (Float) context[1]);
                    LootParams params = builder.create(LootContextParamSets.BLOCK);
                    for (int roll = 0; roll < ROLLS; roll++) {
                        RandomSource random = sequences.get(sequence, WORLD_SEED);
                        LootContext lootContext = contexts.newInstance(params, random, lookup);
                        List<String> stacks = new ArrayList<>();
                        table.getRandomItems(lootContext, stack -> stacks.add(hex(stack, registries)));
                        out.println(name + "/" + index + "/" + c + "/" + roll + "=" + String.join(",", stacks) + "|" + random.nextInt(NEXT_BOUND));
                    }
                }
            }
        }
        out.flush();
    }
}
