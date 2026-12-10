import java.io.BufferedOutputStream;
import java.io.PrintStream;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Optional;
import net.minecraft.SharedConstants;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.Registries;
import net.minecraft.data.registries.VanillaRegistries;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.packs.PackLocationInfo;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.PathPackResources;
import net.minecraft.server.packs.repository.PackSource;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagLoader;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.Interval;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.level.levelgen.Aquifer;
import net.minecraft.world.level.levelgen.LegacyRandomSource;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.NoiseRouter;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.densityfunction.DensityBuffer;
import net.minecraft.world.level.levelgen.densityfunction.DensityFunction;
import net.minecraft.world.level.levelgen.densityfunction.DensitySampler;
import net.minecraft.world.level.levelgen.densityfunction.DensityVolume;
import net.minecraft.world.level.levelgen.densityfunction.SamplerContext;
import net.minecraft.world.level.levelgen.synth.NormalNoise;

public class WorldgenParity {
    static final long[] SEEDS = {0L, 1L, -1L, 42L, 123456789L, -8935476845738935L};
    static final String[] SETTINGS = {"overworld", "nether", "end", "caves", "floating_islands", "amplified", "large_biomes"};
    static final String[] ROUTER = {"temperature", "vegetation", "continents", "erosion", "depth", "ridges", "chunk_surface_level", "final_density"};
    static final String[] AQUIFERS = {"barrier", "fluid_level_floodedness", "fluid_level_spread", "lava", "exclusion", "surface_level"};
    static final int[][] FIXED = {
        {0, 0, 0}, {1, 2, 3}, {-1, -1, -1}, {7, -64, -9}, {-8, 319, 8}, {15, 63, -16},
        {30000000, 100, -30000000}, {-29999999, -64, 29999999}, {33554431, 64, -33554432},
        {1073741824, 0, -1073741824}, {-2000000000, 200, 2000000000}, {4, 8, 4}, {-4, -8, -4}
    };
    static final int RANDOM_POSITIONS = 48;
    static PrintStream out;

    static final class Alpha implements DensitySampler {
        public float sampleValue(SamplerContext context, int x, int y, int z) {
            return Math.floorMod(x * 7 + z * 13, 5) / 4.0F;
        }

        public void sampleVolume(SamplerContext context, DensityBuffer buffer, DensityVolume volume) {
            DensitySampler.sampleVolumeNaive(context, buffer, volume, this);
        }
    }

    static final class Offset implements DensitySampler {
        public float sampleValue(SamplerContext context, int x, int y, int z) {
            return Math.floorMod(x * 3 - z * 5, 11) / 10.0F - 0.5F;
        }

        public void sampleVolume(SamplerContext context, DensityBuffer buffer, DensityVolume volume) {
            DensitySampler.sampleVolumeNaive(context, buffer, volume, this);
        }
    }

    record Named(String name, DensityFunction function, DensitySampler sampler) {}

    static void bits(String label, float value) {
        out.println(label + "=" + Float.floatToIntBits(value));
    }

    static void columns(String label, Named function, SamplerContext context, DensityVolume volume) {
        DensityBuffer buffer = DensityBuffer.createUnpooled(volume.size());
        function.sampler().sampleVolume(context, buffer, volume);
        for (int z = 0; z < volume.sizeZ(); z++) {
            for (int x = 0; x < volume.sizeX(); x++) {
                long hash = 0xcbf29ce484222325L;
                for (int y = 0; y < volume.sizeY(); y++) {
                    hash ^= Float.floatToIntBits(buffer.get(volume.indexUnchecked(x, y, z))) & 0xFFFFFFFFL;
                    hash *= 0x100000001b3L;
                }
                out.println(label + " " + function.name() + " " + x + "," + z + "=" + hash);
            }
        }
    }

    static void points(String label, List<Named> functions, SamplerContext context, int[][] positions) {
        for (int[] p : positions) {
            for (Named function : functions) {
                bits(label + " " + function.name() + " " + p[0] + "," + p[1] + "," + p[2], function.sampler().sampleValue(context, p[0], p[1], p[2]));
            }
        }
    }

    static int[][] randomPositions(long seed) {
        LegacyRandomSource random = new LegacyRandomSource(seed);
        int[][] positions = new int[RANDOM_POSITIONS][];
        for (int i = 0; i < RANDOM_POSITIONS; i++) {
            int x = random.nextInt(20000001) - 10000000;
            int y = random.nextInt(529) - 128;
            int z = random.nextInt(20000001) - 10000000;
            positions[i] = new int[] {x, y, z};
        }
        return positions;
    }

    static void script(HolderGetter<NormalNoise> noises, NoiseGeneratorSettings settings, long seed, String label, ContextMap blending) {
        RandomState state = RandomState.createForTesting(noises, seed, settings);
        NoiseRouter router = settings.noiseRouter();
        DensityFunction[] routerFunctions = {
            router.temperature(), router.vegetation(), router.continents(), router.erosion(),
            router.depth(), router.ridges(), router.chunkSurfaceLevel(), router.finalDensity()
        };
        List<Named> functions = new ArrayList<>();
        for (int i = 0; i < ROUTER.length; i++) {
            functions.add(new Named(ROUTER[i], routerFunctions[i], state.getSampler(routerFunctions[i])));
        }
        if (settings.aquifers().isPresent()) {
            Aquifer.Config aquifers = settings.aquifers().get();
            DensityFunction[] aquiferFunctions = {
                aquifers.barrierNoise(), aquifers.fluidLevelFloodednessNoise(), aquifers.fluidLevelSpreadNoise(),
                aquifers.lavaNoise(), aquifers.exclusion(), aquifers.surfaceLevel()
            };
            for (int i = 0; i < AQUIFERS.length; i++) {
                functions.add(new Named(AQUIFERS[i], aquiferFunctions[i], state.getSampler(aquiferFunctions[i])));
            }
        }
        String prefix = seed + " " + label;
        for (Named function : functions) {
            Interval range = function.function().range();
            bits(prefix + " range " + function.name() + " min", range.min());
            bits(prefix + " range " + function.name() + " max", range.max());
        }
        int minY = settings.noiseSettings().minY();
        int height = settings.noiseSettings().height();
        int chunkX = (int) Math.floorMod(seed * 31L, 41L) - 20;
        int chunkZ = (int) Math.floorMod(seed * 17L, 37L) - 18;
        int blockX = chunkX * 16;
        int blockZ = chunkZ * 16;

        SamplerContext uncached = SamplerContext.builder().setUserFields(blending).build();
        points(prefix + " uncached", functions, uncached, FIXED);
        points(prefix + " uncached", functions, uncached, randomPositions(seed ^ 0x5DEECE66DL));
        DensityVolume cells = new DensityVolume(5, height / 8 + 1, 5, blockX, minY, blockZ, 4, 8, 4);
        for (Named function : functions) {
            columns(prefix + " uncached cells", function, uncached, cells);
        }

        SamplerContext cached = SamplerContext.builder().setUserFields(blending).enableCaches().build();
        DensityVolume chunk = new DensityVolume(16, height, 16, blockX, minY, blockZ);
        columns(prefix + " chunk", functions.get(7), cached, chunk);
        DensityVolume quarts = new DensityVolume(4, height / 4, 4, blockX, minY, blockZ, 4, 4, 4);
        for (int i = 0; i < 6; i++) {
            columns(prefix + " quarts", functions.get(i), cached, quarts);
        }
        columns(prefix + " surface", functions.get(6), cached, new DensityVolume(16, 1, 16, blockX, 0, blockZ));
        if (functions.size() > 8) {
            columns(prefix + " aquifer surface", functions.get(13), cached, new DensityVolume(5, 1, 5, blockX, 0, blockZ, 4, 1, 4));
        }
        DensityVolume misaligned = new DensityVolume(7, 13, 5, blockX + 3, minY + 101, blockZ - 2);
        DensityVolume stepped = new DensityVolume(3, 5, 3, blockX + 1, minY + 37, blockZ + 5, 3, 5, 2);
        DensityVolume column = new DensityVolume(1, height, 1, blockX + 9, minY, blockZ + 4);
        DensityVolume single = new DensityVolume(1, 1, 1, blockX + 2, 70, blockZ + 11);
        for (Named function : functions) {
            columns(prefix + " cells", function, cached, cells);
            columns(prefix + " misaligned", function, cached, misaligned);
            columns(prefix + " stepped", function, cached, stepped);
            columns(prefix + " column", function, cached, column);
            columns(prefix + " single", function, cached, single);
        }
        int[][] probes = {
            {blockX, minY, blockZ}, {blockX + 5, minY + 70, blockZ + 9}, {blockX + 5, minY + 70, blockZ + 9},
            {blockX + 5, minY + 71, blockZ + 9}, {blockX + 15, minY + height - 1, blockZ + 15},
            {blockX + 16, minY, blockZ}, {blockX - 1, 64, blockZ - 1}, {blockX + 9, 70, blockZ + 4},
            {blockX + 40, 70, blockZ + 40}, {blockX + 40 + (1 << 26), 70, blockZ + 40},
            {blockX + 40, 70 + 4096, blockZ + 40}, {blockX + 40, 70, blockZ + 40 - (1 << 26)},
            {blockX + 4, minY + 8, blockZ + 4}, {blockX + 2, 70, blockZ + 11}, {blockX + 2, 0, blockZ + 11},
            {blockX - 300, 12, blockZ + 77}
        };
        points(prefix + " cached", functions, cached, probes);
    }

    static HolderLookup.Provider packRegistries(String pack) {
        PackLocationInfo info = new PackLocationInfo("custom", Component.literal("custom"), PackSource.DEFAULT, Optional.empty());
        MultiPackResourceManager resources = new MultiPackResourceManager(
            PackType.SERVER_DATA, List.of(ServerPacksSource.createVanillaPackSource().fullResources(), new PathPackResources(info, Path.of(pack)))
        );
        LayeredRegistryAccess<RegistryLayer> layers = RegistryLayer.createRegistryAccess();
        List<Registry.PendingTags<?>> staticTags = TagLoader.loadTagsForExistingRegistries(resources, layers.getLayer(RegistryLayer.STATIC));
        List<HolderLookup.RegistryLookup<?>> lookups = TagLoader.buildUpdatedLookups(layers.getAccessForLoading(RegistryLayer.WORLD), staticTags);
        RegistryAccess.Frozen world = RegistryDataLoader.load(resources, lookups, RegistryDataLoader.WORLD_REGISTRIES, Runnable::run).join();
        staticTags.forEach(Registry.PendingTags::apply);
        return layers.replaceFrom(RegistryLayer.WORLD, world).compositeAccess();
    }

    public static void main(String[] args) {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        out = new PrintStream(new BufferedOutputStream(System.out, 1 << 16), false);
        HolderLookup.Provider lookup = args.length > 0 ? packRegistries(args[0]) : VanillaRegistries.createWorldLookup();
        String[] settingsNames = args.length > 0 ? Arrays.copyOfRange(args, 1, args.length) : SETTINGS;
        HolderGetter<NormalNoise> noises = lookup.lookupOrThrow(Registries.NOISE);
        HolderGetter<NoiseGeneratorSettings> settingsLookup = lookup.lookupOrThrow(Registries.NOISE_SETTINGS);
        ContextMap blending = ContextMap.builder().set(Blender.ALPHA_KEY, new Alpha()).set(Blender.OFFSET_KEY, new Offset()).build();
        for (long seed : SEEDS) {
            for (String settingsName : settingsNames) {
                NoiseGeneratorSettings settings = settingsLookup.getOrThrow(ResourceKey.create(Registries.NOISE_SETTINGS, Identifier.parse(settingsName))).value();
                script(noises, settings, seed, settingsName, blending);
            }
        }
        if (args.length == 0) {
            for (long seed : new long[] {0L, 42L}) {
                for (boolean legacy : new boolean[] {false, true}) {
                    NoiseGeneratorSettings settings = settingsLookup.getOrThrow(ResourceKey.create(Registries.NOISE_SETTINGS, Identifier.withDefaultNamespace(legacy ? "nether" : "overworld"))).value();
                    RandomState state = RandomState.createForTesting(noises, seed, settings);
                    List<String> names = new ArrayList<>(lookup.lookupOrThrow(Registries.NOISE).listElementIds().map(key -> key.identifier().toString()).toList());
                    names.sort(null);
                    for (String name : names) {
                        if (name.equals("minecraft:nether/temperature") || name.equals("minecraft:nether/vegetation")) {
                            continue;
                        }
                        var noise = state.getOrCreateNoise(ResourceKey.create(Registries.NOISE, Identifier.parse(name)));
                        for (int[] p : FIXED) {
                            double x = p[0] * 0.75 + 0.125;
                            double y = p[1] * 0.5 - 0.3;
                            double z = p[2] * 1.25 + 0.0625;
                            bits("noise " + seed + " " + legacy + " " + name + " " + p[0] + "," + p[1] + "," + p[2], noise.get(x, y, z));
                        }
                    }
                }
            }
        }
        out.flush();
    }
}
