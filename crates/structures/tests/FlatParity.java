import com.google.gson.JsonElement;
import com.google.gson.JsonParser;
import com.mojang.serialization.JsonOps;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.HolderLookup;
import net.minecraft.resources.RegistryOps;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.chunk.ChunkGeneratorStructureState;
import net.minecraft.world.level.levelgen.FlatLevelSource;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.flat.FlatLevelGeneratorSettings;
import net.minecraft.world.level.levelgen.structure.StructureSet;
import net.minecraft.world.level.levelgen.synth.NormalNoise;

public class FlatParity {
    static final int MIN_Y = -64;
    static final int HEIGHT = 384;

    static void run(String spec, HolderLookup<StructureSet> structureSets, HolderGetter<NormalNoise> noises) throws Exception {
        String[] parts = spec.split(" ", 4);
        String name = parts[0];
        long seed = Long.parseLong(parts[1]);
        int radius = Integer.parseInt(parts[2]);
        JsonElement json = JsonParser.parseString(parts[3]);
        RegistryOps<JsonElement> ops = RegistryOps.create(JsonOps.INSTANCE, StructureParity.registries);
        FlatLevelGeneratorSettings settings = FlatLevelGeneratorSettings.CODEC.parse(ops, json).getOrThrow();
        FlatLevelSource generator = new FlatLevelSource(settings);
        RandomState state = RandomState.createForGenerator(noises, seed, generator, LevelHeightAccessor.create(MIN_Y, HEIGHT));
        ChunkGeneratorStructureState structureState = generator.createState(structureSets, state, seed);
        StructureParity.Dimension dimension = new StructureParity.Dimension(generator, null, MIN_Y, HEIGHT, Level.OVERWORLD);
        PlacementParity.place(new PlacementParity.Run(name, seed, radius), dimension, state, structureState, true);
    }
}
