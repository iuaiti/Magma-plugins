import java.lang.reflect.Constructor;
import java.util.ArrayList;
import java.util.EnumMap;
import net.minecraft.core.Holder;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.LookControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.animal.turtle.Turtle;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;

final class HarnessTurtle extends Turtle {
    MobShell.Navigation navigation;
    boolean ground;
    boolean water;

    HarnessTurtle() {
        super(null, null);
    }

    static HarnessTurtle create(MobShell.Shell level, long seed) {
        HarnessTurtle mob = MobShell.allocate(HarnessTurtle.class);
        MobShell.set(mob, Entity.class, "level", level);
        MobShell.set(mob, Entity.class, "id", 0);
        MobShell.set(mob, Entity.class, "type", EntityTypes.TURTLE);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(1.2F, 0.4F));
        MobShell.set(mob, Entity.class, "eyeHeight", 0.2F);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(mob, Entity.class, "random", RandomSource.create(seed));
        MobShell.set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        mob.navigation = MobShell.navigation(level, mob, new ArrayList<>());
        mob.moveTo(0.5, 0.0, 0.5);
        mob.setHomePos(net.minecraft.core.BlockPos.ZERO);
        try {
            Class<?> type = Class.forName("net.minecraft.world.entity.animal.turtle.Turtle$TurtleMoveControl");
            Constructor<?> constructor = type.getDeclaredConstructor(Turtle.class);
            constructor.setAccessible(true);
            mob.moveControl = (MoveControl<?>) constructor.newInstance(mob);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
        mob.lookControl = new StandardLookControl(mob);
        mob.jumpControl = new JumpControl(mob);
        return mob;
    }

    void baby(boolean baby) {
        this.age = baby ? -1 : 0;
    }

    LookControl look() {
        return this.lookControl;
    }

    MoveControl<?> move() {
        return this.moveControl;
    }

    JumpControl jump() {
        return this.jumpControl;
    }

    boolean jumpingNow() {
        return this.jumping;
    }

    void moveTo(double x, double y, double z) {
        MobShell.place(this, x, y, z, 1.2F, 0.4F);
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        return 0.25;
    }

    @Override
    public boolean onGround() {
        return this.ground;
    }

    @Override
    public boolean isInWater() {
        return this.water;
    }

    @Override
    public boolean isInLiquid() {
        return this.isInWater() || this.isInLava();
    }

    @Override
    public net.minecraft.world.entity.LivingEntity getControllingPassenger() {
        return null;
    }

    @Override
    public Entity getFirstPassenger() {
        return null;
    }

    @Override
    public PathNavigation getNavigation() {
        return this.navigation;
    }
}
