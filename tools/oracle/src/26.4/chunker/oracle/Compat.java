package chunker.oracle;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

import net.minecraft.core.Holder;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.RegistryAccess;
import net.minecraft.server.packs.resources.ResourceManager;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeManager;
import net.minecraft.world.level.biome.BiomeSource;
import net.minecraft.world.level.biome.CachedChunkBiomeResolver;
import net.minecraft.world.level.biome.NoiseBiomeResolver;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.levelgen.Beardifier;
import net.minecraft.world.level.levelgen.ChunkTerrainBuilder;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseChunk;
import net.minecraft.world.level.levelgen.NoiseColumn;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.VerticalAnchor;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.densityfunction.DensityVolume;
import net.minecraft.world.level.levelgen.densityfunction.SamplerContext;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.levelgen.structure.pieces.StructurePieceSerializationContext;
import net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplateManager;
import net.minecraft.world.level.levelgen.synth.NormalNoise;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.material.Fluids;

/** What the oracle needs from the vanilla API that changed between versions: the 26.4 side. */
final class Compat {
    /** The constructor is never run (see `Features.allocate`). */
    abstract static class Level extends net.minecraft.server.level.ServerLevel {
        private BiomeManager uncached;

        Level() {
            super(null, null, null, null, null, null, null, false);
        }

        void useUncachedBiomes(BiomeSource source, RandomState rs, long seed) {
            this.uncached = new BiomeManager(source.createUncachedResolver(rs), BiomeManager.obfuscateSeed(seed));
        }

        @Override
        public Holder<Biome> getUncachedBiome(final int x, final int y, final int z) {
            return this.uncached.getBiome(x, y, z);
        }
    }

    static RandomState randomState(HolderGetter<NormalNoise> noises, long seed, NoiseGeneratorSettings settings) {
        return RandomState.createForTesting(noises, seed, settings);
    }

    static boolean isValid(StructureStart start) {
        return true;
    }

    /** What the `features` task does to the chunk besides decorating it. */
    static void afterFeatures(net.minecraft.world.level.chunk.ProtoChunk chunk) {
        chunk.setNoiseBiomeChunk(null);
    }

    static net.minecraft.nbt.CompoundTag saveChunk(net.minecraft.server.level.ServerLevel level, net.minecraft.world.level.chunk.ChunkAccess chunk) {
        return net.minecraft.world.level.chunk.storage.SerializableChunkData.copyOf(level, chunk).write();
    }

    static void createStructures(net.minecraft.world.level.chunk.ChunkGenerator generator, RegistryAccess world,
                                 net.minecraft.world.level.chunk.ChunkGeneratorStructureState state, net.minecraft.world.level.StructureManager manager,
                                 net.minecraft.world.level.chunk.ChunkAccess chunk, StructureTemplateManager templates,
                                 net.minecraft.resources.ResourceKey<net.minecraft.world.level.Level> dimension) {
        generator.createStructures(world, state, manager, chunk, templates, dimension).join();
    }

    static StructurePieceSerializationContext pieceContext(ResourceManager resources, RegistryAccess world, StructureTemplateManager templates) {
        return new StructurePieceSerializationContext(world, templates);
    }

    /** 0 none, 1 water, 2 flowing water, 3 lava, 4 flowing lava (one fluid type with a `source` property since 26.4). */
    static int fluidType(FluidState fluid) {
        int base = fluid.is(Fluids.WATER) ? 1 : fluid.is(Fluids.LAVA) ? 3 : 0;
        return base == 0 || fluid.isSource() ? base : base + 1;
    }

    static boolean isFalling(FluidState fluid) {
        return !fluid.isEmpty() && fluid.isFalling();
    }

    private static final Map<String, NoiseBiomeResolver> NOISE_BIOMES = new ConcurrentHashMap<>();

    /** The `noise_biomes` step of a chunk. */
    private static NoiseBiomeResolver noiseBiomes(long seed, String sourceName, String settingsId, int cx, int cz, int minY, int height) {
        return NOISE_BIOMES.computeIfAbsent(seed + "|" + sourceName + "|" + settingsId + "|" + cx + "|" + cz + "|" + minY + "|" + height, k -> {
            RandomState rs = Oracle.state(seed, settingsId);
            var containers = PalettedContainerFactory.create(Oracle.world);
            var chunk = new ProtoChunk(new ChunkPos(cx, cz), UpgradeData.EMPTY, LevelHeightAccessor.create(minY, height), containers, null);
            var pool = rs.acquireDensityBufferPool();
            var context = SamplerContext.builder().enableCaches().useBufferArena(pool).build();
            var climate = rs.createClimateSampler(context);
            chunk.fillNoiseBiomesFromNoise(containers,
                Oracle.biomeSource(sourceName).createResolverForChunk(climate, cx << 2, minY >> 2, cz << 2, 4, height >> 2, 4));
            context.clearCaches();
            rs.releaseDensityBufferPool(pool);
            return chunk.getNoiseBiomeChunk();
        });
    }

    /** A chunk after the `biomes` step. */
    private static ProtoChunk biomeChunk(long seed, String sourceName, String settingsId, int cx, int cz, int minY, int height) {
        var chunk = new ProtoChunk(new ChunkPos(cx, cz), UpgradeData.EMPTY, LevelHeightAccessor.create(minY, height),
            PalettedContainerFactory.create(Oracle.world), null);
        NoiseBiomeResolver around = (qx, qy, qz) -> noiseBiomes(seed, sourceName, settingsId, qx >> 2, qz >> 2, minY, height).getNoiseBiome(qx, qy, qz);
        chunk.fillBiomes(new CachedChunkBiomeResolver(chunk, around, BiomeManager.obfuscateSeed(seed)));
        // Kept until the `features` step for the biomes of its neighbours.
        chunk.setNoiseBiomeChunk((net.minecraft.world.level.biome.NoiseBiomeChunk) noiseBiomes(seed, sourceName, settingsId, cx, cz, minY, height));
        chunk.setPersistedStatus(ChunkStatus.BIOMES);
        return chunk;
    }

    static String storedBiomes(long seed, String sourceName, String settingsId, int cx, int cz, int minY, int height) throws Exception {
        var chunk = biomeChunk(seed, sourceName, settingsId, cx, cz, minY, height);
        StringBuilder sb = new StringBuilder();
        String last = null;
        int run = 0;
        for (LevelChunkSection section : chunk.getSections()) {
            for (int y = 0; y < 16; y++) {
                for (int z = 0; z < 16; z++) {
                    for (int x = 0; x < 16; x++) {
                        String name = section.getBiome(x, y, z).unwrapKey().orElseThrow().identifier().getPath();
                        if (name.equals(last)) {
                            run++;
                            continue;
                        }
                        if (last != null) {
                            sb.append(last).append('*').append(run).append(' ');
                        }
                        last = name;
                        run = 1;
                    }
                }
            }
        }
        return sb.append(last).append('*').append(run).toString();
    }

    static String baseColumn(long seed, String sourceName, String settingsId, int x, int z, int minY, int height) throws Exception {
        var generator = new NoiseBasedChunkGenerator(Oracle.biomeSource(sourceName), Holder.direct(Oracle.settings(settingsId)));
        NoiseColumn column = generator.getBaseColumn(x, z, LevelHeightAccessor.create(minY, height), Oracle.state(seed, settingsId));
        StringBuilder sb = new StringBuilder();
        for (int y = 0; y < column.sizeY(); y++) {
            var block = column.getBlockForIndex(y);
            sb.append(block == NoiseColumn.SOLID ? 's' : block == NoiseColumn.AIR ? '.' : 'f');
        }
        return sb.toString();
    }

    /**
     * `NoiseBasedChunkGenerator.buildTerrain` on a fresh ProtoChunk (empty blender). Stage `surface` leaves the
     * carving mask out, `carvers` is the whole step. A non-null dimension adds the beardifier of the structures
     * around the chunk.
     */
    static ProtoChunk buildTerrain(long seed, String sourceName, String settingsId, int cx, int cz, String stage, int dimMinY, int dimHeight,
                                   String dimension) throws Exception {
        NoiseGeneratorSettings ns = Oracle.settings(settingsId);
        RandomState rs = Oracle.state(seed, settingsId);
        BiomeSource source = Oracle.biomeSource(sourceName);
        ProtoChunk chunk = biomeChunk(seed, sourceName, settingsId, cx, cz, dimMinY, dimHeight);
        LevelHeightAccessor heightAccessor = chunk.getHeightAccessorForGeneration();
        var clamped = ns.noiseSettings().clampToHeightAccessor(heightAccessor);
        var generator = new NoiseBasedChunkGenerator(source, Holder.direct(ns));
        var volume = new DensityVolume(16, clamped.height(), 16, cx << 4, clamped.minY(), cz << 4);
        Beardifier beardifier = dimension == null ? Beardifier.EMPTY
            : Structures.beardifier(Oracle.full, Oracle.resources, seed, source, ns, rs, dimension, cx, cz, dimMinY, dimHeight);
        ContextMap fields = ContextMap.builder().set(Beardifier.CONTEXT_KEY, beardifier).build();
        var createNoiseChunk = NoiseBasedChunkGenerator.class.getDeclaredMethod("createNoiseChunk", RandomState.class, DensityVolume.class, ContextMap.class);
        createNoiseChunk.setAccessible(true);
        try (NoiseChunk noiseChunk = (NoiseChunk) createNoiseChunk.invoke(generator, rs, volume, fields)) {
            NoiseBiomeResolver resolver = source.createResolver(ns.noiseRouter().createClimateSampler(noiseChunk.cachingSamplers()));
            Object mask = null;
            java.lang.reflect.Method fill = null;
            for (var method : ChunkTerrainBuilder.class.getDeclaredMethods()) {
                if (method.getName().equals("fillChunk")) {
                    fill = method;
                }
            }
            if (stage.equals("carvers")) {
                var carve = NoiseBasedChunkGenerator.class.getDeclaredMethod("generateCarvingMask", ChunkAccess.class, Blender.class, RandomState.class,
                    net.minecraft.server.level.WorldGenRegion.class, NoiseBiomeResolver.class, LevelHeightAccessor.class, VerticalAnchor.Context.class);
                carve.setAccessible(true);
                mask = carve.invoke(generator, chunk, Blender.empty(), rs, null, resolver, heightAccessor, rs.verticalAnchors());
            }
            var builder = new ChunkTerrainBuilder(rs, noiseChunk.cachingSamplers(), noiseChunk.volumeWithBlocks(), ns.materialRule().value(), chunk,
                chunk.collectBiomesInPalette(new it.unimi.dsi.fastutil.objects.ObjectOpenHashSet<>()));
            fill.invoke(builder, chunk, noiseChunk, mask);
        }
        Heightmap.primeHeightmaps(chunk, ChunkStatus.FINAL_HEIGHTMAPS);
        Heightmap.copyHeightmap(chunk, Heightmap.Types.WORLD_SURFACE, Heightmap.Types.WORLD_SURFACE_WG);
        Heightmap.copyHeightmap(chunk, Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.OCEAN_FLOOR_WG);
        return chunk;
    }

    private Compat() {
    }
}
