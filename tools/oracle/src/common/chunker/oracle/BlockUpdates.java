package chunker.oracle;

import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.world.level.ScheduledTickAccess;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.ticks.LevelTickAccess;
import net.minecraft.world.ticks.ScheduledTick;
import net.minecraft.world.ticks.TickPriority;

/** `BlockState.updateShape` of every block against a set of neighbours, in the region of the last `features` query. */
final class BlockUpdates {
    /** Collects the scheduled ticks as `b` (this block), `o` (another block), `w`, `l` (water, lava). */
    private static final class Ticks implements ScheduledTickAccess {
        private final Block self;
        private final StringBuilder out = new StringBuilder();

        private Ticks(final Block self) {
            this.self = self;
        }

        @Override
        public <T> ScheduledTick<T> createTick(final BlockPos pos, final T type, final int delay, final TickPriority priority) {
            return new ScheduledTick<>(type, pos, delay, priority, 0L);
        }

        @Override
        public <T> ScheduledTick<T> createTick(final BlockPos pos, final T type, final int delay) {
            return new ScheduledTick<>(type, pos, delay, 0L);
        }

        @Override
        public LevelTickAccess<Block> getBlockTicks() {
            return new Recorder<>(type -> this.out.append(type == this.self ? 'b' : 'o'));
        }

        @Override
        public LevelTickAccess<Fluid> getFluidTicks() {
            return new Recorder<>(type -> this.out.append(type.defaultFluidState().is(net.minecraft.tags.FluidTags.WATER) ? 'w' : 'l'));
        }
    }

    private record Recorder<T>(java.util.function.Consumer<T> sink) implements LevelTickAccess<T> {
        @Override
        public void schedule(final ScheduledTick<T> tick) {
            this.sink.accept(tick.type());
        }

        @Override
        public boolean hasScheduledTick(final BlockPos pos, final T type) {
            return false;
        }

        @Override
        public boolean willTickThisTick(final BlockPos pos, final T type) {
            return false;
        }

        @Override
        public int count() {
            return 0;
        }
    }

    private static void put(final BlockPos pos, final BlockState state) {
        var chunk = Features.lastRegion.getChunk(pos);
        chunk.getSection(chunk.getSectionIndex(pos.getY())).setBlockState(pos.getX() & 15, pos.getY() & 15, pos.getZ() & 15, state, false);
    }

    /**
     * `updateshape <x> <y> <z> <max states> <block> <neighbour id>...`: per state (evenly picked), surroundings
     * (air, grass blocks), direction and neighbour: the new state id and the ticks. `self` is the block's default state.
     */
    static String run(final String[] a) {
        BlockPos pos = new BlockPos(Integer.parseInt(a[1]), Integer.parseInt(a[2]), Integer.parseInt(a[3]));
        int max = Integer.parseInt(a[4]);
        Block block = BuiltInRegistries.BLOCK.getValue(Identifier.parse(a[5]));
        var states = block.getStateDefinition().getPossibleStates();
        int count = Math.min(max, states.size());
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < count; i++) {
            BlockState state = states.get((int) ((long) i * states.size() / count));
            for (BlockState around : new BlockState[]{Blocks.AIR.defaultBlockState(), Blocks.GRASS_BLOCK.defaultBlockState()}) {
                for (Direction direction : Direction.values()) {
                    for (int n = 6; n < a.length; n++) {
                        BlockState neighbour = a[n].equals("self") ? block.defaultBlockState()
                            : BuiltInRegistries.BLOCK.getValue(Identifier.parse(a[n])).defaultBlockState();
                        for (Direction d : Direction.values()) {
                            put(pos.relative(d), d == direction ? neighbour : around);
                        }
                        put(pos, state);
                        Ticks ticks = new Ticks(block);
                        String result;
                        try {
                            BlockState updated = state.updateShape(Features.lastRegion, ticks, pos, direction, pos.relative(direction), neighbour,
                                Features.lastRegion.getRandom());
                            result = Block.BLOCK_STATE_REGISTRY.getId(updated) + ticks.out.toString();
                        } catch (RuntimeException e) {
                            result = "x";
                        }
                        sb.append(sb.isEmpty() ? "" : " ").append(result);
                    }
                }
            }
        }
        for (Direction d : Direction.values()) {
            put(pos.relative(d), Blocks.AIR.defaultBlockState());
        }
        put(pos, Blocks.AIR.defaultBlockState());
        return sb.toString();
    }

    /** The pseudo random choices both sides of the comparison make. */
    private static int next(final int[] seed, final int bound) {
        seed[0] = seed[0] * 1103515245 + 12345;
        return (seed[0] >>> 16) % bound;
    }

    /**
     * `updaterandom <x> <y> <z> <rounds> <block> <neighbour id>...`: updates of random states in random 3x3x3 surroundings
     * up to 13 blocks from the position (some shapes depend on it), made of air, the same block, the listed blocks and anything else. Per round: the new state, the ticks, `r` when
     * the random was used and `s` when the block can survive there.
     */
    static String runRandom(final String[] a) {
        BlockPos origin = new BlockPos(Integer.parseInt(a[1]), Integer.parseInt(a[2]), Integer.parseInt(a[3]));
        int rounds = Integer.parseInt(a[4]);
        Block block = BuiltInRegistries.BLOCK.getValue(Identifier.parse(a[5]));
        var states = block.getStateDefinition().getPossibleStates();
        int[] seed = {Block.BLOCK_STATE_REGISTRY.getId(states.get(0))};
        StringBuilder sb = new StringBuilder();
        for (int round = 0; round < rounds; round++) {
            BlockPos pos = origin.offset(next(seed, 14), 0, next(seed, 14));
            BlockState state = states.get(next(seed, states.size()));
            Direction direction = Direction.values()[next(seed, 6)];
            for (int i = 0; i < 27; i++) {
                BlockState cell = switch (next(seed, 5)) {
                    case 0, 1 -> Blocks.AIR.defaultBlockState();
                    case 2 -> states.get(next(seed, states.size()));
                    case 3 -> {
                        var listed = BuiltInRegistries.BLOCK.getValue(Identifier.parse(a[6 + next(seed, a.length - 6)])).getStateDefinition().getPossibleStates();
                        yield listed.get(next(seed, listed.size()));
                    }
                    default -> Block.BLOCK_STATE_REGISTRY.byId(next(seed, Block.BLOCK_STATE_REGISTRY.size()));
                };
                put(pos.offset(i % 3 - 1, i / 9 - 1, i / 3 % 3 - 1), i == 13 ? state : cell);
            }
            Ticks ticks = new Ticks(block);
            var random = net.minecraft.util.RandomSource.create(round);
            BlockPos neighbour = pos.relative(direction);
            String result;
            try {
                boolean survives = state.canSurvive(Features.lastRegion, pos);
                BlockState updated = state.updateShape(Features.lastRegion, ticks, pos, direction, neighbour,
                    Features.lastRegion.getBlockState(neighbour), random);
                boolean used = random.nextInt() != net.minecraft.util.RandomSource.create(round).nextInt();
                result = Block.BLOCK_STATE_REGISTRY.getId(updated) + ticks.out.toString() + (used ? "r" : "") + (survives ? "s" : "");
            } catch (RuntimeException e) {
                result = "x";
            }
            sb.append(sb.isEmpty() ? "" : " ").append(result);
            for (int i = 0; i < 27; i++) {
                put(pos.offset(i % 3 - 1, i / 9 - 1, i / 3 % 3 - 1), Blocks.AIR.defaultBlockState());
            }
        }
        return sb.toString();
    }

    private BlockUpdates() {
    }
}
