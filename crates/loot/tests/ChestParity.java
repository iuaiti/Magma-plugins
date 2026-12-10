import io.netty.buffer.Unpooled;
import it.unimi.dsi.fastutil.objects.ObjectArrayList;
import java.io.BufferedOutputStream;
import java.io.PrintStream;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.List;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderSet;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponentInitializers;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.RegistryFriendlyByteBuf;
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
import net.minecraft.world.Container;
import net.minecraft.world.SimpleContainer;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.saveddata.maps.MapId;
import net.minecraft.world.level.saveddata.maps.MapItemSavedData;
import net.minecraft.world.level.storage.loot.parameters.LootContextParams;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.enchantment.Enchantment;
import net.minecraft.world.item.enchantment.ItemEnchantments;
import net.minecraft.world.level.storage.loot.LootContext;
import net.minecraft.world.level.storage.loot.LootParams;
import net.minecraft.world.level.storage.loot.LootTable;
import net.minecraft.world.level.storage.loot.parameters.LootContextParamSets;
import sun.misc.Unsafe;

public class ChestParity {
    static final String[] FOLDERS = {"chests/", "barrels/", "dispensers/", "pots/", "spawners/", "archaeology/", "equipment/", "gameplay/", "charged_creeper/", "brush/"};
    static final long[] SEEDS = {1L, 42L, -7L, 123_456_789L, -8_935_476_845_738_935L};
    static final float[] LUCKS = {0.0F, 1.5F};
    static final int[] SIZES = {27, 9};
    static final int[] FILLED = {0, 5, 13};
    static final int NEXT_BOUND = 1_000_000;
    static final String[] EXPLORED = {
        "minecraft:chests/abandoned_camp_common_chest",
        "minecraft:chests/abandoned_camp_secret_chest",
        "minecraft:chests/shipwreck_map",
        "minecraft:chests/underwater_ruin_big",
        "minecraft:chests/underwater_ruin_small",
    };
    static final Vec3[] ORIGINS = {new Vec3(12.5, 64.5, -40.5), new Vec3(-300.5, 70.5, 1000.5)};

    static class ShellStructures extends StructureManager {
        ShellStructures() {
            super(null, null, null);
        }

        @Override
        public StructureStart getStructureAt(final BlockPos pos, final HolderSet<Structure> structures) {
            return null;
        }
    }

    static class ShellLevel extends ServerLevel {
        static RegistryAccess registries;
        static StructureManager structures;
        static int nextId;

        ShellLevel() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public FeatureFlagSet enabledFeatures() {
            return FeatureFlags.DEFAULT_FLAGS;
        }

        @Override
        public RegistryAccess registryAccess() {
            return registries;
        }

        @Override
        public StructureManager structureManager() {
            return structures;
        }

        @Override
        public boolean isLoaded(final BlockPos pos) {
            return false;
        }

        @Override
        public BlockPos findNearestMapStructure(final HolderSet<Structure> tag, final BlockPos origin, final int radius, final boolean createReference) {
            if (Math.floorMod(origin.getX() + tag.size() + radius, 3) == 0) {
                return null;
            }
            return new BlockPos(origin.getX() + radius * 16 + (createReference ? 7 : 3), 0, origin.getZ() - radius * 16 / 2);
        }

        @Override
        public MapId getFreeMapId() {
            return new MapId(nextId++);
        }

        @Override
        public void setMapData(final MapId id, final MapItemSavedData data) {
        }

        @Override
        public MapItemSavedData getMapData(final MapId id) {
            return null;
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

    @SuppressWarnings("unchecked")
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
        ShellLevel.registries = registries;
        ShellLevel.structures = (ShellStructures) unsafe.allocateInstance(ShellStructures.class);
        ReloadableServerRegistries.Holder tables = new ReloadableServerRegistries.Holder(lookup);
        ShellLevel level = (ShellLevel) unsafe.allocateInstance(ShellLevel.class);
        Constructor<LootContext> contexts = LootContext.class.getDeclaredConstructor(LootParams.class, RandomSource.class, HolderGetter.Provider.class);
        contexts.setAccessible(true);
        Method randomItems = LootTable.class.getDeclaredMethod("getRandomItems", LootContext.class);
        randomItems.setAccessible(true);
        Method availableSlots = LootTable.class.getDeclaredMethod("getAvailableSlots", Container.class, RandomSource.class);
        availableSlots.setAccessible(true);
        Method shuffleAndSplit = LootTable.class.getDeclaredMethod("shuffleAndSplitItems", ObjectArrayList.class, int.class, RandomSource.class);
        shuffleAndSplit.setAccessible(true);
        List<String> names = new ArrayList<>();
        for (ResourceKey<LootTable> key : lookup.lookupOrThrow(Registries.LOOT_TABLE).listElementIds().toList()) {
            String path = key.identifier().getPath();
            for (String folder : FOLDERS) {
                if (path.startsWith(folder)) {
                    names.add(key.identifier().toString());
                }
            }
        }
        names.sort(null);
        for (String name : names) {
            LootTable table = tables.getLootTable(ResourceKey.create(Registries.LOOT_TABLE, net.minecraft.resources.Identifier.parse(name)));
            for (int s = 0; s < SEEDS.length; s++) {
                for (int l = 0; l < LUCKS.length; l++) {
                    for (int c = 0; c < SIZES.length * 2; c++) {
                        LootParams params = new LootParams.Builder(level).withLuck(LUCKS[l]).create(LootContextParamSets.EMPTY);
                        out.println(name + "/" + s + "/" + l + "/" + c + "=" + fill(table, params, c, SEEDS[s], lookup, contexts, randomItems, availableSlots, shuffleAndSplit, registries));
                    }
                }
            }
        }
        for (String name : EXPLORED) {
            LootTable table = tables.getLootTable(ResourceKey.create(Registries.LOOT_TABLE, net.minecraft.resources.Identifier.parse(name)));
            for (int s = 0; s < SEEDS.length; s++) {
                for (int o = 0; o < ORIGINS.length; o++) {
                    for (int c = 0; c < SIZES.length * 2; c++) {
                        ShellLevel.nextId = 0;
                        LootParams params = new LootParams.Builder(level).withParameter(LootContextParams.ORIGIN, ORIGINS[o]).create(LootContextParamSets.CHEST);
                        out.println("explore/" + name + "/" + s + "/" + o + "/" + c + "=" + fill(table, params, c, SEEDS[s], lookup, contexts, randomItems, availableSlots, shuffleAndSplit, registries));
                    }
                }
            }
        }
        out.flush();
    }

    @SuppressWarnings("unchecked")
    static String fill(LootTable table, LootParams params, int c, long seed, HolderLookup.Provider lookup, Constructor<LootContext> contexts, Method randomItems, Method availableSlots, Method shuffleAndSplit, RegistryAccess registries) throws Exception {
        int size = SIZES[c / 2];
        SimpleContainer container = new SimpleContainer(size);
        if (c % 2 == 1) {
            for (int slot : FILLED) {
                if (slot < size) {
                    container.setItem(slot, new ItemStack(Items.STICK));
                }
            }
        }
        RandomSource random = RandomSource.create(seed);
        LootContext context = contexts.newInstance(params, random, lookup);
        ObjectArrayList<ItemStack> stacks = (ObjectArrayList<ItemStack>) randomItems.invoke(table, context);
        List<Integer> slots = (List<Integer>) availableSlots.invoke(table, container, random);
        shuffleAndSplit.invoke(table, stacks, slots.size(), random);
        List<String> filled = new ArrayList<>();
        for (ItemStack stack : stacks) {
            if (slots.isEmpty()) {
                break;
            }
            int slot = slots.remove(slots.size() - 1);
            filled.add(slot + ":" + hex(stack, registries));
        }
        return String.join(",", filled) + "|" + random.nextInt(NEXT_BOUND);
    }
}
