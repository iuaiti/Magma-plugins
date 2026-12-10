import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.lang.reflect.Proxy;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayDeque;
import java.util.Deque;
import java.util.IdentityHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.OptionalInt;
import java.util.Set;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderOwner;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.Rotations;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.particles.ParticleOptions;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.nbt.NbtOps;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.network.syncher.EntityDataSerializers;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.npc.villager.VillagerData;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.ResolvableProfile;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import org.joml.Quaternionfc;
import org.joml.Vector3fc;
import sun.misc.Unsafe;

public class EntityDataLayouts {
    static final Unsafe UNSAFE = unsafe();
    static final HolderOwner<Object> OWNER = new HolderOwner<>() {
    };

    static Unsafe unsafe() {
        try {
            Field field = Unsafe.class.getDeclaredField("theUnsafe");
            field.setAccessible(true);
            return (Unsafe) field.get(null);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    static final class Shell extends ServerLevel {
        Shell() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public RegistryAccess registryAccess() {
            return (RegistryAccess) Proxy.newProxyInstance(
                EntityDataLayouts.class.getClassLoader(), new Class<?>[] {RegistryAccess.class}, EntityDataLayouts::access
            );
        }
    }

    static Object access(Object proxy, Method method, Object[] args) {
        if (method.getName().equals("lookupOrThrow") || method.getName().equals("lookup")) {
            ResourceKey<?> registry = (ResourceKey<?>) args[0];
            Object lookup = Proxy.newProxyInstance(
                EntityDataLayouts.class.getClassLoader(), new Class<?>[] {Registry.class}, (inner, call, values) -> registry(registry, call, values)
            );
            return method.getName().equals("lookup") ? Optional.of(lookup) : lookup;
        }
        throw new UnsupportedOperationException("registry access " + method.getName());
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    static Object registry(ResourceKey<?> registry, Method method, Object[] args) {
        return switch (method.getName()) {
            case "get" -> Optional.of(Holder.Reference.createStandAlone((HolderOwner) OWNER, (ResourceKey) args[0]));
            case "getAny" -> Optional.of(
                Holder.Reference.createStandAlone((HolderOwner) OWNER, ResourceKey.create((ResourceKey) registry, Identifier.withDefaultNamespace("any")))
            );
            case "hashCode" -> System.identityHashCode(registry);
            default -> throw new UnsupportedOperationException("registry " + method.getName());
        };
    }

    static Class<?> entityClass(EntityType<?> type) throws ReflectiveOperationException {
        if (type == EntityTypes.PLAYER) {
            return ServerPlayer.class;
        }
        Field factoryField = EntityType.class.getDeclaredField("factory");
        factoryField.setAccessible(true);
        EntityType.EntityFactory<?> factory = (EntityType.EntityFactory<?>) factoryField.get(type);
        try {
            return factory.create((EntityType) type, null).getClass();
        } catch (RuntimeException error) {
            String constructed = null;
            for (StackTraceElement frame : error.getStackTrace()) {
                if (frame.getMethodName().equals("<init>") && frame.getClassName().startsWith("net.minecraft.")) {
                    constructed = frame.getClassName();
                }
            }
            if (constructed == null) {
                throw error;
            }
            return Class.forName(constructed);
        }
    }

    static Map<EntityDataAccessor<?>, String[]> accessorNames(Class<?> leaf) throws IllegalAccessException {
        Map<EntityDataAccessor<?>, String[]> names = new IdentityHashMap<>();
        for (Class<?> owner = leaf; owner != null; owner = owner.getSuperclass()) {
            for (Field field : owner.getDeclaredFields()) {
                if (Modifier.isStatic(field.getModifiers()) && EntityDataAccessor.class.isAssignableFrom(field.getType())) {
                    field.setAccessible(true);
                    names.putIfAbsent((EntityDataAccessor<?>) field.get(null), new String[] {owner.getSimpleName(), field.getName()});
                }
            }
        }
        return names;
    }

    static String holder(Holder<?> holder) {
        return holder.unwrapKey().map(key -> key.registry().toString() + " " + key.identifier()).orElse("unbound");
    }

    static String render(Object value) {
        if (value instanceof Optional<?> optional && optional.orElse(null) instanceof Component component) {
            return "some " + ComponentSerialization.CODEC.encodeStart(NbtOps.INSTANCE, component).getOrThrow();
        }
        if (value instanceof Optional<?> optional) {
            return optional.isEmpty() ? "empty" : "some " + render(optional.get());
        }
        if (value instanceof OptionalInt optional) {
            return optional.isEmpty() ? "empty" : "some " + optional.getAsInt();
        }
        if (value instanceof List<?> list) {
            return list.isEmpty() ? "empty" : "list " + list;
        }
        if (value instanceof Float number) {
            return Integer.toString(Float.floatToRawIntBits(number));
        }
        if (value instanceof Byte number) {
            return Integer.toString(number & 0xFF);
        }
        if (value instanceof Number || value instanceof Boolean || value instanceof String) {
            return value.toString();
        }
        if (value instanceof Component component) {
            return component.getString();
        }
        if (value instanceof ItemStack stack) {
            return stack.isEmpty() ? "empty" : BuiltInRegistries.ITEM.getKey(stack.getItem()).toString();
        }
        if (value instanceof BlockState state) {
            return Integer.toString(Block.getId(state));
        }
        if (value instanceof Holder<?> holder) {
            return holder(holder);
        }
        if (value instanceof Rotations rotations) {
            return Float.floatToRawIntBits(rotations.x()) + " " + Float.floatToRawIntBits(rotations.y()) + " " + Float.floatToRawIntBits(rotations.z());
        }
        if (value instanceof BlockPos pos) {
            return pos.getX() + " " + pos.getY() + " " + pos.getZ();
        }
        if (value instanceof Vector3fc vector) {
            return Float.floatToRawIntBits(vector.x()) + " " + Float.floatToRawIntBits(vector.y()) + " " + Float.floatToRawIntBits(vector.z());
        }
        if (value instanceof Quaternionfc quaternion) {
            return Float.floatToRawIntBits(quaternion.x()) + " " + Float.floatToRawIntBits(quaternion.y()) + " " + Float.floatToRawIntBits(quaternion.z())
                + " " + Float.floatToRawIntBits(quaternion.w());
        }
        if (value instanceof VillagerData data) {
            return holder(data.type()) + " " + holder(data.profession()) + " " + data.level();
        }
        if (value instanceof ParticleOptions particle) {
            return BuiltInRegistries.PARTICLE_TYPE.getKey(particle.getType()).toString();
        }
        if (value instanceof ResolvableProfile) {
            return "default";
        }
        if (value instanceof Enum<?> constant) {
            return Integer.toString(enumId(constant));
        }
        return value.toString();
    }

    static int enumId(Enum<?> constant) {
        for (String name : new String[] {"id", "getId", "get3DDataValue"}) {
            try {
                Method method = constant.getClass().getMethod(name);
                if (method.getReturnType() == int.class) {
                    return (int) method.invoke(constant);
                }
            } catch (ReflectiveOperationException ignored) {
            }
        }
        return constant.ordinal();
    }

    static String serializerName(Object serializer) throws IllegalAccessException {
        for (Field field : EntityDataSerializers.class.getDeclaredFields()) {
            if (Modifier.isStatic(field.getModifiers()) && Modifier.isPublic(field.getModifiers()) && field.get(null) == serializer) {
                return field.getName();
            }
        }
        throw new IllegalStateException("unnamed serializer " + serializer);
    }

    static JsonArray slots(EntityType<?> type, Shell level) throws ReflectiveOperationException {
        Class<?> leaf = entityClass(type);
        Entity entity = (Entity) UNSAFE.allocateInstance(leaf);
        Field levelField = Entity.class.getDeclaredField("level");
        levelField.setAccessible(true);
        levelField.set(entity, level);
        Field randomField = Entity.class.getDeclaredField("random");
        randomField.setAccessible(true);
        randomField.set(entity, RandomSource.create(0L));
        SynchedEntityData.Builder builder = new SynchedEntityData.Builder(entity);
        Map<EntityDataAccessor<?>, String[]> names = accessorNames(leaf);
        defineBase(builder, entity);
        Method define = Entity.class.getDeclaredMethod("defineSynchedData", SynchedEntityData.Builder.class);
        define.setAccessible(true);
        define.invoke(entity, builder);
        Field itemsField = SynchedEntityData.Builder.class.getDeclaredField("itemsById");
        itemsField.setAccessible(true);
        SynchedEntityData.DataItem<?>[] items = (SynchedEntityData.DataItem<?>[]) itemsField.get(builder);
        JsonArray slots = new JsonArray();
        for (SynchedEntityData.DataItem<?> item : items) {
            EntityDataAccessor<?> accessor = item.getAccessor();
            String[] name = names.getOrDefault(accessor, new String[] {"?", "?"});
            JsonObject slot = new JsonObject();
            slot.addProperty("index", accessor.id());
            slot.addProperty("owner", name[0]);
            slot.addProperty("field", name[1]);
            slot.addProperty("serializer", EntityDataSerializers.getSerializedId(accessor.serializer()));
            slot.addProperty("serializer_name", serializerName(accessor.serializer()));
            slot.addProperty("default", render(item.getValue()));
            slots.add(slot);
        }
        return slots;
    }

    static JsonArray lineage(Class<?> leaf) {
        Set<String> names = new LinkedHashSet<>();
        Deque<Class<?>> pending = new ArrayDeque<>();
        pending.add(leaf);
        while (!pending.isEmpty()) {
            Class<?> type = pending.poll();
            if (type.getName().startsWith("net.minecraft.") && names.add(type.getSimpleName())) {
                if (type.getSuperclass() != null) {
                    pending.add(type.getSuperclass());
                }
                pending.addAll(List.of(type.getInterfaces()));
            }
        }
        JsonArray lineage = new JsonArray();
        names.forEach(lineage::add);
        return lineage;
    }

    @SuppressWarnings("unchecked")
    static void defineBase(SynchedEntityData.Builder builder, Entity entity) throws ReflectiveOperationException {
        Object[][] base = {
            {"DATA_SHARED_FLAGS_ID", (byte) 0},
            {"DATA_AIR_SUPPLY_ID", entity.getMaxAirSupply()},
            {"DATA_CUSTOM_NAME_VISIBLE", false},
            {"DATA_CUSTOM_NAME", Optional.empty()},
            {"DATA_SILENT", false},
            {"DATA_NO_GRAVITY", false},
            {"DATA_POSE", Pose.STANDING},
            {"DATA_TICKS_FROZEN", 0},
        };
        for (Object[] entry : base) {
            Field field = Entity.class.getDeclaredField((String) entry[0]);
            field.setAccessible(true);
            builder.define((EntityDataAccessor<Object>) field.get(null), entry[1]);
        }
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Shell level = (Shell) UNSAFE.allocateInstance(Shell.class);
        Field components = Holder.Reference.class.getDeclaredField("components");
        components.setAccessible(true);
        for (Item item : BuiltInRegistries.ITEM) {
            Holder.Reference<Item> holder = item.builtInRegistryHolder();
            if (components.get(holder) == null) {
                holder.bindComponents(DataComponentMap.EMPTY);
            }
        }
        JsonArray types = new JsonArray();
        for (int id = 0; id < BuiltInRegistries.ENTITY_TYPE.size(); id++) {
            EntityType<?> type = BuiltInRegistries.ENTITY_TYPE.byId(id);
            JsonObject entry = new JsonObject();
            entry.addProperty("id", BuiltInRegistries.ENTITY_TYPE.getKey(type).toString());
            try {
                entry.add("lineage", lineage(entityClass(type)));
                entry.add("slots", slots(type, level));
            } catch (ReflectiveOperationException | RuntimeException error) {
                Throwable cause = error.getCause() != null ? error.getCause() : error;
                entry.addProperty("error", cause.toString());
            }
            types.add(entry);
        }
        Files.writeString(Path.of(args[0]), types.toString());
    }
}
