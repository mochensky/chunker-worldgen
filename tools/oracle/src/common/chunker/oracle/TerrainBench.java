package chunker.oracle;

import java.util.Locale;
import java.util.Map;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;

/**
 * The Java side of the terrain benchmark: the chunks of the `bench_terrain` example, one thread, two warm-up passes
 * and five timed ones.
 */
public final class TerrainBench {
    private static final int CHUNKS = 400;
    static volatile Object sink;

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var load = Oracle.class.getDeclaredMethod("loadRegistries");
        load.setAccessible(true);
        load.invoke(null);
        Map<?, ?> remembered = rememberedBiomes();
        for (int pass = -1; pass <= 5; pass++) {
            long start = System.nanoTime();
            for (int i = 0; i < CHUNKS; i++) {
                // Both sides resolve the biomes of the 3x3 chunks around for every chunk.
                remembered.clear();
                sink = Compat.buildTerrain(12345L, "overworld", "minecraft:overworld", 300 + i % 20, -200 + i / 20, "carvers", -64, 384, null);
            }
            double seconds = (System.nanoTime() - start) / 1e9;
            System.out.printf(Locale.ROOT, "%s %d: %.2f ms/chunk, %.1f chunks/s%n", pass < 1 ? "warm-up" : "pass", pass < 1 ? pass + 2 : pass,
                seconds * 1000 / CHUNKS, CHUNKS / seconds);
        }
        System.exit(0);
    }

    /** The biomes that the oracle of 26.4 keeps between chunks for the tests. */
    private static Map<?, ?> rememberedBiomes() throws Exception {
        try {
            var field = Compat.class.getDeclaredField("NOISE_BIOMES");
            field.setAccessible(true);
            return (Map<?, ?>) field.get(null);
        } catch (NoSuchFieldException e) {
            return new java.util.HashMap<>();
        }
    }
}
