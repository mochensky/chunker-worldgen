package chunker.oracle;

import net.minecraft.core.Holder;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.RegistryAccess;
import net.minecraft.server.packs.resources.ResourceManager;
import net.minecraft.world.level.biome.BiomeSource;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.densityfunction.DensityVolume;
import net.minecraft.world.level.levelgen.densityfunction.SamplerContext;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.levelgen.structure.pieces.StructurePieceSerializationContext;
import net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplateManager;
import net.minecraft.world.level.levelgen.synth.NormalNoise;
import net.minecraft.world.level.material.FluidState;

/** What the oracle needs from the vanilla API that changed between versions: the 26.3 side. */
final class Compat {
    /** The constructor is never run (see `Features.allocate`). */
    abstract static class Level extends net.minecraft.server.level.ServerLevel {
        private net.minecraft.world.level.biome.BiomeResolver uncached;

        Level() {
            super(null, null, null, null, null, null, false, 0L, null, false);
        }

        void useUncachedBiomes(BiomeSource source, RandomState rs, long seed) {
            this.uncached = source.createUncachedResolver(rs);
        }

        @Override
        public net.minecraft.world.level.biome.BiomeResolver uncachedBiomeResolver() {
            return this.uncached;
        }
    }

    static RandomState randomState(HolderGetter<NormalNoise> noises, long seed, NoiseGeneratorSettings settings) {
        return RandomState.create(noises, seed, settings);
    }

    static boolean isValid(StructureStart start) {
        return start.isValid();
    }

    /** What the `features` task does to the chunk besides decorating it. */
    static void afterFeatures(net.minecraft.world.level.chunk.ProtoChunk chunk) {
    }

    static net.minecraft.nbt.CompoundTag saveChunk(net.minecraft.server.level.ServerLevel level, net.minecraft.world.level.chunk.ChunkAccess chunk) {
        return net.minecraft.world.level.chunk.storage.SerializableChunkData.copyOf(level, chunk).write();
    }

    static void createStructures(net.minecraft.world.level.chunk.ChunkGenerator generator, RegistryAccess world,
                                 net.minecraft.world.level.chunk.ChunkGeneratorStructureState state, net.minecraft.world.level.StructureManager manager,
                                 net.minecraft.world.level.chunk.ChunkAccess chunk, StructureTemplateManager templates,
                                 net.minecraft.resources.ResourceKey<net.minecraft.world.level.Level> dimension) {
        generator.createStructures(world, state, manager, chunk, templates, dimension);
    }

    static StructurePieceSerializationContext pieceContext(ResourceManager resources, RegistryAccess world, StructureTemplateManager templates) {
        return new StructurePieceSerializationContext(resources, world, templates);
    }

    /** 0 none, 1 water, 2 flowing water, 3 lava, 4 flowing lava. */
    static int fluidType(FluidState fluid) {
        var type = fluid.getType();
        return type == net.minecraft.world.level.material.Fluids.WATER ? 1 : type == net.minecraft.world.level.material.Fluids.FLOWING_WATER ? 2
            : type == net.minecraft.world.level.material.Fluids.LAVA ? 3 : type == net.minecraft.world.level.material.Fluids.FLOWING_LAVA ? 4 : 0;
    }

    static boolean isFalling(FluidState fluid) {
        return !fluid.isEmpty() && fluid.getValue(net.minecraft.world.level.material.FlowingFluid.FALLING);
    }

    static String storedBiomes(long seed, String sourceName, String settingsId, int cx, int cz, int minY, int height) throws Exception {
        throw new UnsupportedOperationException("26.3 stores the noise biomes: use `biomes`");
    }

    static String baseColumn(long seed, String sourceName, String settingsId, int x, int z, int minY, int height) throws Exception {
        throw new UnsupportedOperationException("26.4+");
    }

    /** Runs the vanilla terrain step pieces on a fresh ProtoChunk (no structures, empty blender). */
    static net.minecraft.world.level.chunk.ProtoChunk buildTerrain(long seed, String sourceName, String settingsId, int cx, int cz, String stage, int dimMinY, int dimHeight)
        throws Exception {
        return buildTerrain(seed, sourceName, settingsId, cx, cz, stage, dimMinY, dimHeight, null);
    }

    /** A non-null dimension adds the beardifier of the structures around the chunk. */
    static net.minecraft.world.level.chunk.ProtoChunk buildTerrain(long seed, String sourceName, String settingsId, int cx, int cz, String stage, int dimMinY, int dimHeight,
                                                                           String dimension) throws Exception {
        NoiseGeneratorSettings ns = Oracle.settings(settingsId);
        RandomState rs = Oracle.state(seed, settingsId);
        var source = Oracle.biomeSource(sourceName);
        var pos = new net.minecraft.world.level.ChunkPos(cx, cz);
        var heightAccessor = net.minecraft.world.level.LevelHeightAccessor.create(dimMinY, dimHeight);
        var clamped = ns.noiseSettings().clampToHeightAccessor(heightAccessor);
        int minY = dimMinY, height = dimHeight;
        var containers = net.minecraft.world.level.chunk.PalettedContainerFactory.create(Oracle.world);
        var chunk = new net.minecraft.world.level.chunk.ProtoChunk(pos, net.minecraft.world.level.chunk.UpgradeData.EMPTY, heightAccessor, containers, null);
        var pool = rs.acquireDensityBufferPool();
        var climate = rs.createClimateSampler(SamplerContext.builder().enableCaches().useBufferArena(pool).build());
        chunk.fillBiomesFromNoise(source.createResolverForChunk(climate, cx << 2, minY >> 2, cz << 2, 4, height >> 2, 4));
        rs.releaseDensityBufferPool(pool);
        chunk.setPersistedStatus(net.minecraft.world.level.chunk.status.ChunkStatus.BIOMES);

        var gen = new net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator(source, Holder.direct(ns));
        var pickerMethod = net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator.class.getDeclaredMethod("createFluidPicker", NoiseGeneratorSettings.class);
        pickerMethod.setAccessible(true);
        var picker = (net.minecraft.world.level.levelgen.Aquifer.FluidPicker) pickerMethod.invoke(null, ns);
        var volume = new DensityVolume(16, clamped.height(), 16, pos.getMinBlockX(), clamped.minY(), pos.getMinBlockZ());
        try (var noiseChunk = new net.minecraft.world.level.levelgen.NoiseChunk(
            rs, dimension == null ? net.minecraft.world.level.levelgen.Beardifier.EMPTY
                : Structures.beardifier(Oracle.full, Oracle.resources, seed, source, ns, rs, dimension, cx, cz, dimMinY, dimHeight), ns, picker, net.minecraft.world.level.levelgen.blending.Blender.empty(), volume)) {
            var doFill = net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator.class.getDeclaredMethod(
                "doFill", net.minecraft.world.level.levelgen.NoiseChunk.class, net.minecraft.world.level.chunk.ChunkAccess.class);
            doFill.setAccessible(true);
            doFill.invoke(gen, noiseChunk, chunk);
            if (stage.equals("surface") || stage.equals("carvers")) {
                var neighbors = new java.util.HashMap<Long, net.minecraft.world.level.chunk.ProtoChunk>();
                for (int dz = -1; dz <= 1; dz++) {
                    for (int dx = -1; dx <= 1; dx++) {
                        if (dx == 0 && dz == 0) {
                            neighbors.put(net.minecraft.world.level.ChunkPos.pack(cx, cz), chunk);
                            continue;
                        }
                        var np = new net.minecraft.world.level.ChunkPos(cx + dx, cz + dz);
                        var n = new net.minecraft.world.level.chunk.ProtoChunk(np, net.minecraft.world.level.chunk.UpgradeData.EMPTY, heightAccessor, containers, null);
                        var npool = rs.acquireDensityBufferPool();
                        var nclimate = rs.createClimateSampler(SamplerContext.builder().enableCaches().useBufferArena(npool).build());
                        n.fillBiomesFromNoise(source.createResolverForChunk(nclimate, (cx + dx) << 2, minY >> 2, (cz + dz) << 2, 4, height >> 2, 4));
                        rs.releaseDensityBufferPool(npool);
                        n.setPersistedStatus(net.minecraft.world.level.chunk.status.ChunkStatus.BIOMES);
                        neighbors.put(net.minecraft.world.level.ChunkPos.pack(cx + dx, cz + dz), n);
                    }
                }
                var uncached = source.createUncachedResolver(rs);
                net.minecraft.world.level.biome.BiomeResolver regionBiomes = (qx, qy, qz) -> {
                    var c = neighbors.get(net.minecraft.world.level.ChunkPos.pack(qx >> 2, qz >> 2));
                    return c != null ? c.getNoiseBiome(qx, qy, qz) : uncached.getNoiseBiome(qx, qy, qz);
                };
                var biomeManager = new net.minecraft.world.level.biome.BiomeManager(regionBiomes, net.minecraft.world.level.biome.BiomeManager.obfuscateSeed(seed));
                java.util.Set<Holder<net.minecraft.world.level.biome.Biome>> possible = new java.util.HashSet<>();
                for (var n : neighbors.values()) {
                    n.collectBiomesInPalette(possible);
                }
                var genContext = new net.minecraft.world.level.levelgen.WorldGenerationContext(gen, chunk.getHeightAccessorForGeneration());
                rs.surfaceSystem().buildSurface(rs, biomeManager, genContext, chunk, noiseChunk, ns.materialRule().value(), possible);
                if (stage.equals("carvers")) {
                    var carvers = net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator.class.getDeclaredMethod(
                        "generateCarvers",
                        net.minecraft.world.level.chunk.ChunkAccess.class,
                        net.minecraft.world.level.levelgen.blending.Blender.class,
                        net.minecraft.world.level.levelgen.NoiseChunk.class,
                        RandomState.class,
                        net.minecraft.world.level.biome.BiomeManager.class,
                        net.minecraft.server.level.WorldGenRegion.class,
                        net.minecraft.world.level.levelgen.material.rule.MaterialRule.class
                    );
                    carvers.setAccessible(true);
                    carvers.invoke(gen, chunk, net.minecraft.world.level.levelgen.blending.Blender.empty(), noiseChunk, rs, biomeManager, null, ns.materialRule().value());
                    net.minecraft.world.level.levelgen.Heightmap.primeHeightmaps(chunk, java.util.EnumSet.of(
                        net.minecraft.world.level.levelgen.Heightmap.Types.MOTION_BLOCKING,
                        net.minecraft.world.level.levelgen.Heightmap.Types.MOTION_BLOCKING_NO_LEAVES,
                        net.minecraft.world.level.levelgen.Heightmap.Types.OCEAN_FLOOR,
                        net.minecraft.world.level.levelgen.Heightmap.Types.WORLD_SURFACE));
                }
            }
        }
        return chunk;
    }

    private Compat() {
    }
}
