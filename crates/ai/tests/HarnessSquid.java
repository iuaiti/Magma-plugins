import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import net.minecraft.core.Holder;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityEquipment;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.InterpolationHandler;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.MoverType;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.AttributeInstance;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.ai.sensing.Sensing;
import net.minecraft.world.entity.animal.squid.Squid;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;

final class HarnessSquid extends Squid implements MobShell.Recorded {
    static final float WIDTH = 0.8F;
    static final float HEIGHT = 0.8F;

    List<String> events;
    boolean alive;
    boolean inWater;
    int levitation;
    LivingEntity hurtBy;

    HarnessSquid() {
        super(null, null);
    }

    static HarnessSquid create(MobShell.Shell level, RandomSource random, int id) {
        HarnessSquid squid = MobShell.allocate(HarnessSquid.class);
        MobShell.set(squid, Entity.class, "level", level);
        MobShell.set(squid, Entity.class, "id", id);
        MobShell.set(squid, Entity.class, "type", EntityTypes.SQUID);
        MobShell.set(squid, Entity.class, "dimensions", EntityDimensions.scalable(WIDTH, HEIGHT));
        MobShell.set(squid, Entity.class, "eyeHeight", 0.4F);
        MobShell.set(squid, Entity.class, "random", random);
        MobShell.set(squid, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(squid, Entity.class, "interpolationHandler", InterpolationHandler.NO_OP);
        MobShell.set(squid, LivingEntity.class, "equipment", new EntityEquipment());
        MobShell.set(squid, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        MobShell.set(squid, Mob.class, "sensing", new Sensing(squid));
        MobShell.set(squid, Mob.class, "navigation", MobShell.allocate(MobShell.Navigation.class));
        MobShell.set(squid, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(squid, Mob.class, "targetSelector", new GoalSelector());
        MobShell.set(squid, Squid.class, "movementVector", Vec3.ZERO);
        squid.lookControl = new StandardLookControl(squid);
        squid.moveControl = new MoveControl<>(squid);
        squid.jumpControl = new JumpControl(squid);
        squid.events = new ArrayList<>();
        squid.alive = true;
        squid.levitation = -1;
        squid.registerGoals();
        level.entities.add(squid);
        return squid;
    }

    @Override
    public List<String> events() {
        return this.events;
    }

    GoalSelector goals() {
        return this.goalSelector;
    }

    void moveTo(double x, double y, double z) {
        MobShell.place(this, x, y, z, WIDTH, HEIGHT);
    }

    void setTouchingWater(boolean touching) {
        this.inWater = touching;
    }

    @Override
    public AttributeInstance getAttribute(Holder<Attribute> attribute) {
        return null;
    }

    @Override
    public boolean isInWater() {
        return this.inWater;
    }

    @Override
    public boolean isInLiquid() {
        return this.isInWater() || this.isInLava();
    }

    void setIdle(int ticks) {
        this.noActionTime = ticks;
    }

    int idle() {
        return this.noActionTime;
    }

    Object field(String name) {
        try {
            java.lang.reflect.Field field = Squid.class.getDeclaredField(name);
            field.setAccessible(true);
            return field.get(this);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    @Override
    public void move(MoverType type, Vec3 delta) {
        this.moveTo(this.getX() + delta.x, this.getY() + delta.y, this.getZ() + delta.z);
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        return attribute == Attributes.AIR_DRAG_MODIFIER ? 1.0 : 0.0;
    }

    @Override
    public boolean isNoGravity() {
        return false;
    }

    @Override
    protected boolean isImmobile() {
        return !this.alive;
    }

    @Override
    public boolean isEffectiveAi() {
        return true;
    }

    @Override
    public boolean isFallFlying() {
        return false;
    }

    @Override
    public boolean hasEffect(Holder<MobEffect> effect) {
        return effect == MobEffects.LEVITATION && this.levitation >= 0;
    }

    @Override
    public MobEffectInstance getEffect(Holder<MobEffect> effect) {
        return this.hasEffect(effect) ? new MobEffectInstance(MobEffects.LEVITATION, 100, this.levitation) : null;
    }

    @Override
    public LivingEntity getControllingPassenger() {
        return null;
    }

    @Override
    public Entity getFirstPassenger() {
        return null;
    }

    @Override
    protected void applyEffectsFromBlocks() {
    }

    @Override
    protected void pushEntities() {
    }

    @Override
    public int getTicksFrozen() {
        return 0;
    }

    @Override
    public void setTicksFrozen(int ticks) {
    }

    @Override
    public boolean canPickUpLoot() {
        return false;
    }

    @Override
    public boolean is(TagKey<EntityType<?>> tag) {
        return false;
    }

    @Override
    public boolean isAlive() {
        return this.alive;
    }

    @Override
    public boolean isAgeLocked() {
        return false;
    }

    @Override
    public LivingEntity getLastHurtByMob() {
        return this.hurtBy;
    }

    @Override
    public PathNavigation getNavigation() {
        return MobShell.allocate(MobShell.Navigation.class);
    }
}
