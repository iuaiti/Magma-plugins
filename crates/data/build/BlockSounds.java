import java.io.BufferedWriter;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import net.minecraft.SharedConstants;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.sounds.BlockSoundSet;
import net.minecraft.world.level.block.state.BlockState;

public class BlockSounds {
    public static void main(String[] args) throws IOException {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Map<String, Integer> setIds = new HashMap<>();
        List<String> sets = new ArrayList<>();
        StringBuilder states = new StringBuilder();
        for (int id = 0; id < Block.BLOCK_STATE_REGISTRY.size(); id++) {
            BlockState state = Block.BLOCK_STATE_REGISTRY.byId(id);
            Optional<ResourceKey<BlockSoundSet>> key = state.getSounds();
            int setId = -1;
            if (key.isPresent()) {
                String name = key.get().identifier().toString();
                Integer known = setIds.get(name);
                if (known == null) {
                    known = sets.size();
                    setIds.put(name, known);
                    sets.add(name);
                }
                setId = known;
            }
            if (id > 0) {
                states.append(',');
            }
            states.append(setId);
        }
        try (BufferedWriter out = Files.newBufferedWriter(Path.of(args[0]), StandardCharsets.UTF_8)) {
            out.write("{\"sets\":[");
            for (int i = 0; i < sets.size(); i++) {
                if (i > 0) {
                    out.write(',');
                }
                out.write('"' + sets.get(i) + '"');
            }
            out.write("],\"states\":[");
            out.write(states.toString());
            out.write("]}");
        }
    }
}
