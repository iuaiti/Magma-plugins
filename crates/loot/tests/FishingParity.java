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
import net.minecraft.world.entity.projectile.FishingHook;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.Biomes;
import net.minecraft.world.level.storage.loot.BuiltInLootTables;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.enchantment.Enchantment;
import net.minecraft.world.item.enchantment.ItemEnchantments;
import net.minecraft.core.component.DataComponents;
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

public class FishingParity {
    static final long WORLD_SEED = 1_234_567L;
    static final int ROLLS = 150;
    static final int NEXT_BOUND = 1_000_000;
    static final Object[][] CONTEXTS = {
        {0.0F, true, false},
        {0.0F, false, false},
        {0.0F, false, true},
        {1.0F, true, true},
        {3.0F, true, false},
        {6.0F, false, true},
        {-2.0F, true, false},
    };

    static class ShellLevel extends ServerLevel {
        Holder<Biome> biome;

        ShellLevel() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public boolean isLoaded(BlockPos pos) {
            return true;
        }

        @Override
        public Holder<Biome> getBiome(BlockPos pos) {
            return this.biome;
        }

        @Override
        public FeatureFlagSet enabledFeatures() {
            return FeatureFlags.DEFAULT_FLAGS;
        }
    }

    static String enchantments(ItemStack stack, RegistryAccess registries) {
        List<String> found = new ArrayList<>();
        Registry<Enchantment> registry = registries.lookupOrThrow(Registries.ENCHANTMENT);
        for (var component : List.of(DataComponents.ENCHANTMENTS, DataComponents.STORED_ENCHANTMENTS)) {
            ItemEnchantments held = stack.get(component);
            if (held == null || held.isEmpty()) {
                continue;
            }
            List<int[]> entries = new ArrayList<>();
            held.entrySet().forEach(entry -> entries.add(new int[] {registry.getId(entry.getKey().value()), entry.getIntValue()}));
            entries.sort((a, b) -> Integer.compare(a[0], b[0]));
            entries.forEach(entry -> found.add(entry[0] + ":" + entry[1]));
            stack.set(component, ItemEnchantments.EMPTY);
        }
        return String.join(";", found);
    }

    static String hex(ItemStack stack, RegistryAccess registries) {
        String enchanted = enchantments(stack, registries);
        RegistryFriendlyByteBuf buf = new RegistryFriendlyByteBuf(Unpooled.buffer(), registries);
        ItemStack.OPTIONAL_STREAM_CODEC.encode(buf, stack);
        byte[] bytes = new byte[buf.readableBytes()];
        buf.readBytes(bytes);
        return HexFormat.of().formatHex(bytes) + "[" + enchanted + "]";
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
        Holder<Biome> jungle = lookup.lookupOrThrow(Registries.BIOME).getOrThrow(Biomes.JUNGLE);
        Holder<Biome> plains = lookup.lookupOrThrow(Registries.BIOME).getOrThrow(Biomes.PLAINS);
        ShellLevel level = (ShellLevel) unsafe.allocateInstance(ShellLevel.class);
        FishingHook hook = (FishingHook) unsafe.allocateInstance(FishingHook.class);
        Field openWater = FishingHook.class.getDeclaredField("openWater");
        openWater.setAccessible(true);
        Constructor<LootContext> contexts = LootContext.class.getDeclaredConstructor(LootParams.class, RandomSource.class, HolderGetter.Provider.class);
        contexts.setAccessible(true);
        LootTable table = tables.getLootTable(BuiltInLootTables.FISHING);
        ItemStack rod = new ItemStack(BuiltInRegistries.ITEM.getValue(Identifier.parse("minecraft:fishing_rod")));
        RandomSequences sequences = new RandomSequences();
        Identifier sequence = Identifier.parse("minecraft:gameplay/fishing");
        for (int c = 0; c < CONTEXTS.length; c++) {
            Object[] context = CONTEXTS[c];
            openWater.setBoolean(hook, (Boolean) context[1]);
            level.biome = (Boolean) context[2] ? jungle : plains;
            LootParams params = new LootParams.Builder(level)
                .withParameter(LootContextParams.ORIGIN, new Vec3(10.5, 62.0, -20.5))
                .withParameter(LootContextParams.TOOL, rod)
                .withParameter(LootContextParams.THIS_ENTITY, hook)
                .withLuck((Float) context[0])
                .create(LootContextParamSets.FISHING);
            for (int roll = 0; roll < ROLLS; roll++) {
                RandomSource random = sequences.get(sequence, WORLD_SEED);
                LootContext lootContext = contexts.newInstance(params, random, lookup);
                List<String> stacks = new ArrayList<>();
                table.getRandomItems(lootContext, stack -> stacks.add(hex(stack, registries)));
                out.println(c + "/" + roll + "=" + String.join(",", stacks) + "|" + random.nextInt(NEXT_BOUND));
            }
        }
        out.flush();
    }
}
