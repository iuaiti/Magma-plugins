import java.io.BufferedWriter;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import net.minecraft.core.Holder;
import net.minecraft.SharedConstants;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.FluidTags;
import net.minecraft.tags.TagKey;
import net.minecraft.tags.TagLoader;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.DoorBlock;
import net.minecraft.world.level.block.FenceGateBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.BlockStateProperties;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathComputationType;

public class PathfindingBlocks {
    static final int LAND = 1;
    static final int WATER = 2;
    static final int AIR = 4;
    static final int SOLID = 8;
    static final int DOOR = 16;
    static final int HAND_DOOR = 32;
    static final int OPEN = 64;
    static final int FENCE_GATE = 512;
    static final int LIT = 1024;
    static final int FLUID_SHIFT = 11;

    static final PathComputationType[] TYPES = {PathComputationType.LAND, PathComputationType.WATER, PathComputationType.AIR};
    static final List<TagKey<Fluid>> TAGS = List.of(FluidTags.WATER, FluidTags.LAVA);

    public static void main(String[] args) throws IOException {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        MultiPackResourceManager resources = new MultiPackResourceManager(PackType.SERVER_DATA, List.of(ServerPacksSource.createVanillaPackSource().fullResources()));
        TagLoader.loadTagsForExistingRegistries(resources, new RegistryAccess.ImmutableRegistryAccess(List.<Registry<?>>of(BuiltInRegistries.BLOCK, BuiltInRegistries.FLUID))).forEach(Registry.PendingTags::apply);
        int states = Block.BLOCK_STATE_REGISTRY.size();
        int[] shipped = pathfindable(states);
        bindFluidTags(List.of(), List.of());
        int[] base = pathfindable(states);
        List<List<int[]>> rules = new ArrayList<>();
        for (int id = 0; id < states; id++) {
            rules.add(new ArrayList<>());
        }
        for (int tag = 0; tag < TAGS.size(); tag++) {
            for (Fluid fluid : BuiltInRegistries.FLUID) {
                List<Fluid> only = List.of(fluid);
                bindFluidTags(tag == 0 ? only : List.of(), tag == 1 ? only : List.of());
                int[] with = pathfindable(states);
                for (int id = 0; id < states; id++) {
                    int changed = with[id] ^ base[id];
                    for (int type = 0; type < TYPES.length; type++) {
                        if ((changed & 1 << type) != 0) {
                            rules.get(id).add(new int[] {type, tag, BuiltInRegistries.FLUID.getId(fluid)});
                        }
                    }
                }
            }
        }
        List<Fluid> every = BuiltInRegistries.FLUID.stream().toList();
        check(states, base, rules, List.of(), every, "every fluid in lava");
        check(states, base, rules, every, List.of(), "every fluid in water");
        check(states, base, rules, every, every, "every fluid in both tags");
        TagLoader.loadTagsForExistingRegistries(resources, new RegistryAccess.ImmutableRegistryAccess(List.<Registry<?>>of(BuiltInRegistries.FLUID))).forEach(Registry.PendingTags::apply);
        int[] again = pathfindable(states);
        for (int id = 0; id < states; id++) {
            if (again[id] != shipped[id] || again[id] != predicted(base[id], rules.get(id))) {
                throw new IllegalStateException("state " + id + " is not pathfindable by one fluid tag test under the shipped tags");
            }
        }
        try (BufferedWriter out = Files.newBufferedWriter(Path.of(args[0]), StandardCharsets.UTF_8)) {
            for (int id = 0; id < states; id++) {
                BlockState state = Block.BLOCK_STATE_REGISTRY.byId(id);
                Block block = state.getBlock();
                int flags = base[id];
                if (state.isSolid()) {
                    flags |= SOLID;
                }
                if (block instanceof DoorBlock door) {
                    flags |= DOOR;
                    if (door.type().canOpenByHand()) {
                        flags |= HAND_DOOR;
                    }
                }
                if (state.hasProperty(BlockStateProperties.OPEN) && state.getValue(BlockStateProperties.OPEN)) {
                    flags |= OPEN;
                }
                if (block instanceof FenceGateBlock) {
                    flags |= FENCE_GATE;
                }
                if (state.hasProperty(BlockStateProperties.LIT) && state.getValue(BlockStateProperties.LIT)) {
                    flags |= LIT;
                }
                flags |= BuiltInRegistries.FLUID.getId(state.getFluidState().getType()) << FLUID_SHIFT;
                out.write(Integer.toString(flags));
                for (int[] rule : rules.get(id)) {
                    out.write(" " + rule[0] + " " + rule[1] + " " + rule[2]);
                }
                out.write('\n');
            }
        }
    }

    static int[] pathfindable(int states) {
        int[] found = new int[states];
        for (int id = 0; id < states; id++) {
            BlockState state = Block.BLOCK_STATE_REGISTRY.byId(id);
            for (int type = 0; type < TYPES.length; type++) {
                if (state.isPathfindable(TYPES[type])) {
                    found[id] |= 1 << type;
                }
            }
        }
        return found;
    }

    static void bindFluidTags(List<Fluid> water, List<Fluid> lava) {
        Map<TagKey<Fluid>, List<Holder<Fluid>>> tags = Map.of(FluidTags.WATER, holders(water), FluidTags.LAVA, holders(lava));
        BuiltInRegistries.FLUID.prepareTagReload(new TagLoader.LoadResult<>(Registries.FLUID, tags)).apply();
    }

    static List<Holder<Fluid>> holders(List<Fluid> fluids) {
        List<Holder<Fluid>> holders = new ArrayList<>();
        for (Fluid fluid : fluids) {
            holders.add(fluid.builtInRegistryHolder());
        }
        return holders;
    }

    static int predicted(int base, List<int[]> rules) {
        int value = base;
        for (int[] rule : rules) {
            Fluid fluid = BuiltInRegistries.FLUID.byId(rule[2]);
            if (fluid.builtInRegistryHolder().is(TAGS.get(rule[1]))) {
                value ^= 1 << rule[0];
            }
        }
        return value;
    }

    static void check(int states, int[] base, List<List<int[]>> rules, List<Fluid> water, List<Fluid> lava, String what) {
        bindFluidTags(water, lava);
        int[] found = pathfindable(states);
        for (int id = 0; id < states; id++) {
            if (rules.get(id).stream().map(rule -> rule[0]).distinct().count() != rules.get(id).size()) {
                throw new IllegalStateException("state " + id + " reads more than one fluid tag for one computation type");
            }
            if (found[id] != predicted(base[id], rules.get(id))) {
                throw new IllegalStateException("state " + id + " is not pathfindable by one fluid tag test with " + what);
            }
        }
    }
}
