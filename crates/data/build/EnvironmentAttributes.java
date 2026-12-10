import java.io.BufferedWriter;
import java.io.IOException;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.attribute.AttributeRange;
import net.minecraft.world.attribute.AttributeTypes;
import net.minecraft.world.attribute.EnvironmentAttribute;
import com.mojang.serialization.JsonOps;
import com.google.gson.JsonPrimitive;

public class EnvironmentAttributes {
    private static <T> String defaultJson(EnvironmentAttribute<T> attribute) {
        return attribute.valueCodec().encodeStart(JsonOps.INSTANCE, attribute.defaultValue()).getOrThrow().toString();
    }

    public static void main(String[] args) throws IOException, ReflectiveOperationException {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Field rangeField = EnvironmentAttribute.class.getDeclaredField("valueRange");
        rangeField.setAccessible(true);
        StringBuilder out = new StringBuilder("[");
        for (EnvironmentAttribute<?> attribute : BuiltInRegistries.ENVIRONMENT_ATTRIBUTE) {
            if (out.length() > 1) {
                out.append(',');
            }
            String name = BuiltInRegistries.ENVIRONMENT_ATTRIBUTE.getKey(attribute).toString();
            String type = BuiltInRegistries.ATTRIBUTE_TYPE.getKey(attribute.type()).toString();
            out.append("[\"").append(name).append("\",\"").append(type).append("\",").append(attribute.isSyncable()).append(',').append(attribute.isPositional());
            out.append(',').append(new JsonPrimitive(defaultJson(attribute)).toString());
            if (attribute.type() == AttributeTypes.FLOAT || attribute.type() == AttributeTypes.ANGLE_DEGREES) {
                @SuppressWarnings("unchecked")
                AttributeRange<Float> range = (AttributeRange<Float>) rangeField.get(attribute);
                out.append(',').append(Float.floatToRawIntBits(range.sanitize(Float.NEGATIVE_INFINITY)));
                out.append(',').append(Float.floatToRawIntBits(range.sanitize(Float.POSITIVE_INFINITY)));
            }
            out.append(']');
        }
        out.append(']');
        try (BufferedWriter writer = Files.newBufferedWriter(Path.of(args[0]), StandardCharsets.UTF_8)) {
            writer.write(out.toString());
        }
    }
}
