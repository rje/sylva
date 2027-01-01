//! Built-in species recipe catalog — 563 recipes spanning all 11 botanical families.

use anyhow::{Context, Result};
use std::path::Path;
use sylva_core::SpeciesRecipe;

pub const BUILTIN_RECIPES: &[(&str, &str)] = &[
    // 1. Broadleaf Trees
    ("english_oak", include_str!("../../../recipes/english_oak.toml")),
    ("silver_birch", include_str!("../../../recipes/silver_birch.toml")),
    ("weeping_willow", include_str!("../../../recipes/weeping_willow.toml")),
    ("japanese_maple", include_str!("../../../recipes/japanese_maple.toml")),
    ("olive_tree", include_str!("../../../recipes/olive_tree.toml")),
    // 2. Conifers & Needled Trees
    ("scots_pine", include_str!("../../../recipes/scots_pine.toml")),
    ("norway_spruce", include_str!("../../../recipes/norway_spruce.toml")),
    ("italian_cypress", include_str!("../../../recipes/italian_cypress.toml")),
    // 3. Palms & Cycads
    ("coconut_palm", include_str!("../../../recipes/coconut_palm.toml")),
    ("date_palm", include_str!("../../../recipes/date_palm.toml")),
    ("fan_palm", include_str!("../../../recipes/fan_palm.toml")),
    // 4. Ferns & Frond Plants
    ("sword_fern", include_str!("../../../recipes/sword_fern.toml")),
    ("bracken_fern", include_str!("../../../recipes/bracken_fern.toml")),
    ("tree_fern", include_str!("../../../recipes/tree_fern.toml")),
    // 5. Shrubs, Bushes & Hedges
    ("boxwood_hedge", include_str!("../../../recipes/boxwood_hedge.toml")),
    ("rhododendron", include_str!("../../../recipes/rhododendron.toml")),
    ("sagebrush", include_str!("../../../recipes/sagebrush.toml")),
    // 6. Vines, Ivies & Creepers
    ("english_ivy", include_str!("../../../recipes/english_ivy.toml")),
    ("wisteria_vine", include_str!("../../../recipes/wisteria_vine.toml")),
    // 7. Grasses, Reeds & Bamboo
    ("meadow_grass", include_str!("../../../recipes/meadow_grass.toml")),
    ("pampas_grass", include_str!("../../../recipes/pampas_grass.toml")),
    ("giant_bamboo", include_str!("../../../recipes/giant_bamboo.toml")),
    // 8. Herbaceous, Wildflowers & Crops
    ("sunflower", include_str!("../../../recipes/sunflower.toml")),
    ("lavender", include_str!("../../../recipes/lavender.toml")),
    ("wheat_clump", include_str!("../../../recipes/wheat_clump.toml")),
    // 9. Succulents & Cacti
    ("echeveria_rosette", include_str!("../../../recipes/echeveria_rosette.toml")),
    ("agave", include_str!("../../../recipes/agave.toml")),
    ("saguaro_cactus", include_str!("../../../recipes/saguaro_cactus.toml")),
    // 10. Fungi, Moss & Epiphytes
    ("amanita_mushroom", include_str!("../../../recipes/amanita_mushroom.toml")),
    ("chanterelle_cluster", include_str!("../../../recipes/chanterelle_cluster.toml")),
    ("forest_moss_cushion", include_str!("../../../recipes/forest_moss_cushion.toml")),
    // 11. Deadwood, Exposed Roots & Debris
    ("weathered_snag", include_str!("../../../recipes/weathered_snag.toml")),
    ("fallen_log", include_str!("../../../recipes/fallen_log.toml")),
    ("forest_floor_debris", include_str!("../../../recipes/forest_floor_debris.toml")),
    // Added on 24 December 2026: broadleaf
    ("apple_tree", include_str!("../../../recipes/apple_tree.toml")),
    ("arabica_coffee", include_str!("../../../recipes/arabica_coffee.toml")),
    ("banyan_fig", include_str!("../../../recipes/banyan_fig.toml")),
    ("baobab", include_str!("../../../recipes/baobab.toml")),
    ("black_alder", include_str!("../../../recipes/black_alder.toml")),
    ("black_poplar", include_str!("../../../recipes/black_poplar.toml")),
    ("blue_gum", include_str!("../../../recipes/blue_gum.toml")),
    ("breadfruit", include_str!("../../../recipes/breadfruit.toml")),
    ("carob_tree", include_str!("../../../recipes/carob_tree.toml")),
    ("common_ash", include_str!("../../../recipes/common_ash.toml")),
    ("common_hawthorn", include_str!("../../../recipes/common_hawthorn.toml")),
    ("common_walnut", include_str!("../../../recipes/common_walnut.toml")),
    ("cork_oak", include_str!("../../../recipes/cork_oak.toml")),
    ("crystal_tree", include_str!("../../../recipes/crystal_tree.toml")),
    ("european_beech", include_str!("../../../recipes/european_beech.toml")),
    ("european_hornbeam", include_str!("../../../recipes/european_hornbeam.toml")),
    ("european_spindle", include_str!("../../../recipes/european_spindle.toml")),
    ("ginkgo", include_str!("../../../recipes/ginkgo.toml")),
    ("guelder_rose", include_str!("../../../recipes/guelder_rose.toml")),
    ("jacaranda", include_str!("../../../recipes/jacaranda.toml")),
    ("kapok_tree", include_str!("../../../recipes/kapok_tree.toml")),
    ("london_plane", include_str!("../../../recipes/london_plane.toml")),
    ("mango_tree", include_str!("../../../recipes/mango_tree.toml")),
    ("quaking_aspen", include_str!("../../../recipes/quaking_aspen.toml")),
    ("rain_tree", include_str!("../../../recipes/rain_tree.toml")),
    ("red_mangrove", include_str!("../../../recipes/red_mangrove.toml")),
    ("river_birch", include_str!("../../../recipes/river_birch.toml")),
    ("sea_buckthorn", include_str!("../../../recipes/sea_buckthorn.toml")),
    ("small_leaved_linden", include_str!("../../../recipes/small_leaved_linden.toml")),
    ("southern_magnolia", include_str!("../../../recipes/southern_magnolia.toml")),
    ("sweet_chestnut", include_str!("../../../recipes/sweet_chestnut.toml")),
    ("sweet_orange", include_str!("../../../recipes/sweet_orange.toml")),
    ("sycamore_maple", include_str!("../../../recipes/sycamore_maple.toml")),
    ("twisted_hollow_tree", include_str!("../../../recipes/twisted_hollow_tree.toml")),
    ("umbrella_thorn", include_str!("../../../recipes/umbrella_thorn.toml")),
    ("white_willow", include_str!("../../../recipes/white_willow.toml")),
    ("wild_cherry", include_str!("../../../recipes/wild_cherry.toml")),
    ("world_tree", include_str!("../../../recipes/world_tree.toml")),
    ("wych_elm", include_str!("../../../recipes/wych_elm.toml")),
    ("yoshino_cherry", include_str!("../../../recipes/yoshino_cherry.toml")),
    // Added on 24 December 2026: conifer
    ("bald_cypress", include_str!("../../../recipes/bald_cypress.toml")),
    ("common_juniper", include_str!("../../../recipes/common_juniper.toml")),
    ("douglas_fir", include_str!("../../../recipes/douglas_fir.toml")),
    ("european_larch", include_str!("../../../recipes/european_larch.toml")),
    ("mountain_pine", include_str!("../../../recipes/mountain_pine.toml")),
    ("silver_fir", include_str!("../../../recipes/silver_fir.toml")),
    ("stone_pine", include_str!("../../../recipes/stone_pine.toml")),
    ("swiss_stone_pine", include_str!("../../../recipes/swiss_stone_pine.toml")),
    ("western_red_cedar", include_str!("../../../recipes/western_red_cedar.toml")),
    // Added on 24 December 2026: fern
    ("maidenhair_fern", include_str!("../../../recipes/maidenhair_fern.toml")),
    ("staghorn_fern", include_str!("../../../recipes/staghorn_fern.toml")),
    // Added on 24 December 2026: fungi
    ("alien_carpet", include_str!("../../../recipes/alien_carpet.toml")),
    ("giant_glowcap", include_str!("../../../recipes/giant_glowcap.toml")),
    ("reindeer_lichen", include_str!("../../../recipes/reindeer_lichen.toml")),
    ("shelf_fungus_tower", include_str!("../../../recipes/shelf_fungus_tower.toml")),
    ("sphagnum_moss", include_str!("../../../recipes/sphagnum_moss.toml")),
    ("spore_shrub", include_str!("../../../recipes/spore_shrub.toml")),
    ("star_moss", include_str!("../../../recipes/star_moss.toml")),
    // Added on 24 December 2026: grass
    ("asian_rice", include_str!("../../../recipes/asian_rice.toml")),
    ("broadleaf_cattail", include_str!("../../../recipes/broadleaf_cattail.toml")),
    ("broadleaf_plantain", include_str!("../../../recipes/broadleaf_plantain.toml")),
    ("common_bluebell", include_str!("../../../recipes/common_bluebell.toml")),
    ("common_reed", include_str!("../../../recipes/common_reed.toml")),
    ("cotton_grass", include_str!("../../../recipes/cotton_grass.toml")),
    ("feather_grass", include_str!("../../../recipes/feather_grass.toml")),
    ("maize", include_str!("../../../recipes/maize.toml")),
    ("marram_grass", include_str!("../../../recipes/marram_grass.toml")),
    ("singing_reeds", include_str!("../../../recipes/singing_reeds.toml")),
    ("soft_rush", include_str!("../../../recipes/soft_rush.toml")),
    ("wild_garlic", include_str!("../../../recipes/wild_garlic.toml")),
    ("yellow_iris", include_str!("../../../recipes/yellow_iris.toml")),
    // Added on 24 December 2026: herbaceous
    ("banana_plant", include_str!("../../../recipes/banana_plant.toml")),
    ("bird_of_paradise", include_str!("../../../recipes/bird_of_paradise.toml")),
    ("cabbage", include_str!("../../../recipes/cabbage.toml")),
    ("common_dandelion", include_str!("../../../recipes/common_dandelion.toml")),
    ("common_poppy", include_str!("../../../recipes/common_poppy.toml")),
    ("cornflower", include_str!("../../../recipes/cornflower.toml")),
    ("creeping_thistle", include_str!("../../../recipes/creeping_thistle.toml")),
    ("edelweiss", include_str!("../../../recipes/edelweiss.toml")),
    ("fireweed", include_str!("../../../recipes/fireweed.toml")),
    ("foxglove", include_str!("../../../recipes/foxglove.toml")),
    ("giant_kelp", include_str!("../../../recipes/giant_kelp.toml")),
    ("lobster_claw_heliconia", include_str!("../../../recipes/lobster_claw_heliconia.toml")),
    ("moss_campion", include_str!("../../../recipes/moss_campion.toml")),
    ("moth_orchid", include_str!("../../../recipes/moth_orchid.toml")),
    ("oxeye_daisy", include_str!("../../../recipes/oxeye_daisy.toml")),
    ("primrose", include_str!("../../../recipes/primrose.toml")),
    ("pumpkin_vine", include_str!("../../../recipes/pumpkin_vine.toml")),
    ("sacred_lotus", include_str!("../../../recipes/sacred_lotus.toml")),
    ("stinging_nettle", include_str!("../../../recipes/stinging_nettle.toml")),
    ("taro", include_str!("../../../recipes/taro.toml")),
    ("tomato_plant", include_str!("../../../recipes/tomato_plant.toml")),
    ("torch_ginger", include_str!("../../../recipes/torch_ginger.toml")),
    ("tree_philodendron", include_str!("../../../recipes/tree_philodendron.toml")),
    ("water_hyacinth", include_str!("../../../recipes/water_hyacinth.toml")),
    ("white_clover", include_str!("../../../recipes/white_clover.toml")),
    ("white_water_lily", include_str!("../../../recipes/white_water_lily.toml")),
    ("wood_anemone", include_str!("../../../recipes/wood_anemone.toml")),
    // Added on 24 December 2026: palm
    ("alien_umbrella_tree", include_str!("../../../recipes/alien_umbrella_tree.toml")),
    ("dragon_tree", include_str!("../../../recipes/dragon_tree.toml")),
    ("joshua_tree", include_str!("../../../recipes/joshua_tree.toml")),
    ("travellers_palm", include_str!("../../../recipes/travellers_palm.toml")),
    // Added on 24 December 2026: shrub
    ("bigleaf_hydrangea", include_str!("../../../recipes/bigleaf_hydrangea.toml")),
    ("bilberry", include_str!("../../../recipes/bilberry.toml")),
    ("black_elder", include_str!("../../../recipes/black_elder.toml")),
    ("blackthorn", include_str!("../../../recipes/blackthorn.toml")),
    ("bog_myrtle", include_str!("../../../recipes/bog_myrtle.toml")),
    ("bramble", include_str!("../../../recipes/bramble.toml")),
    ("buttonbush", include_str!("../../../recipes/buttonbush.toml")),
    ("common_hazel", include_str!("../../../recipes/common_hazel.toml")),
    ("common_lilac", include_str!("../../../recipes/common_lilac.toml")),
    ("common_myrtle", include_str!("../../../recipes/common_myrtle.toml")),
    ("crowberry", include_str!("../../../recipes/crowberry.toml")),
    ("dog_rose", include_str!("../../../recipes/dog_rose.toml")),
    ("dwarf_birch", include_str!("../../../recipes/dwarf_birch.toml")),
    ("european_holly", include_str!("../../../recipes/european_holly.toml")),
    ("forsythia", include_str!("../../../recipes/forsythia.toml")),
    ("garden_croton", include_str!("../../../recipes/garden_croton.toml")),
    ("garden_privet", include_str!("../../../recipes/garden_privet.toml")),
    ("glass_thornbush", include_str!("../../../recipes/glass_thornbush.toml")),
    ("grey_willow", include_str!("../../../recipes/grey_willow.toml")),
    ("gum_rockrose", include_str!("../../../recipes/gum_rockrose.toml")),
    ("heather", include_str!("../../../recipes/heather.toml")),
    ("japanese_camellia", include_str!("../../../recipes/japanese_camellia.toml")),
    ("labrador_tea", include_str!("../../../recipes/labrador_tea.toml")),
    ("lantern_bush", include_str!("../../../recipes/lantern_bush.toml")),
    ("lingonberry", include_str!("../../../recipes/lingonberry.toml")),
    ("mastic_shrub", include_str!("../../../recipes/mastic_shrub.toml")),
    ("ocotillo", include_str!("../../../recipes/ocotillo.toml")),
    ("oleander", include_str!("../../../recipes/oleander.toml")),
    ("red_osier_dogwood", include_str!("../../../recipes/red_osier_dogwood.toml")),
    ("rosemary", include_str!("../../../recipes/rosemary.toml")),
    ("spanish_broom", include_str!("../../../recipes/spanish_broom.toml")),
    ("tendril_shrub", include_str!("../../../recipes/tendril_shrub.toml")),
    // Added on 24 December 2026: succulent
    ("aloe_vera", include_str!("../../../recipes/aloe_vera.toml")),
    ("ember_tree", include_str!("../../../recipes/ember_tree.toml")),
    ("golden_barrel_cactus", include_str!("../../../recipes/golden_barrel_cactus.toml")),
    ("prickly_pear", include_str!("../../../recipes/prickly_pear.toml")),
    ("tank_bromeliad", include_str!("../../../recipes/tank_bromeliad.toml")),
    ("tree_euphorbia", include_str!("../../../recipes/tree_euphorbia.toml")),
    // Added on 24 December 2026: vine
    ("golden_pothos", include_str!("../../../recipes/golden_pothos.toml")),
    ("honeysuckle", include_str!("../../../recipes/honeysuckle.toml")),
    ("monkey_ladder_liana", include_str!("../../../recipes/monkey_ladder_liana.toml")),
    ("monstera", include_str!("../../../recipes/monstera.toml")),
    // Added with 1.5.1
    ("biting_stonecrop", include_str!("../../../recipes/biting_stonecrop.toml")),
    ("bull_kelp", include_str!("../../../recipes/bull_kelp.toml")),
    ("cardboard_palm", include_str!("../../../recipes/cardboard_palm.toml")),
    ("common_duckweed", include_str!("../../../recipes/common_duckweed.toml")),
    ("common_liverwort", include_str!("../../../recipes/common_liverwort.toml")),
    ("common_polypody", include_str!("../../../recipes/common_polypody.toml")),
    ("eastern_cape_blue_cycad", include_str!("../../../recipes/eastern_cape_blue_cycad.toml")),
    ("eelgrass", include_str!("../../../recipes/eelgrass.toml")),
    ("male_fern", include_str!("../../../recipes/male_fern.toml")),
    ("sea_lettuce", include_str!("../../../recipes/sea_lettuce.toml")),
    ("spanish_moss", include_str!("../../../recipes/spanish_moss.toml")),
    ("travellers_joy", include_str!("../../../recipes/travellers_joy.toml")),
    ("trumpet_vine", include_str!("../../../recipes/trumpet_vine.toml")),
    ("virginia_creeper", include_str!("../../../recipes/virginia_creeper.toml")),
    ("water_lettuce", include_str!("../../../recipes/water_lettuce.toml")),
    // Measured from published sources
    ("alder_buckthorn", include_str!("../../../recipes/alder_buckthorn.toml")),
    ("bird_nest_fern", include_str!("../../../recipes/bird_nest_fern.toml")),
    ("cloudberry", include_str!("../../../recipes/cloudberry.toml")),
    ("common_medlar", include_str!("../../../recipes/common_medlar.toml")),
    ("crack_willow", include_str!("../../../recipes/crack_willow.toml")),
    ("elephant_ear", include_str!("../../../recipes/elephant_ear.toml")),
    ("gooseberry", include_str!("../../../recipes/gooseberry.toml")),
    ("mountain_avens", include_str!("../../../recipes/mountain_avens.toml")),
    ("organ_pipe_cactus", include_str!("../../../recipes/organ_pipe_cactus.toml")),
    ("pineapple", include_str!("../../../recipes/pineapple.toml")),
    ("european_grape_vine", include_str!("../../../recipes/european_grape_vine.toml")),
    ("garden_potato", include_str!("../../../recipes/garden_potato.toml")),
    ("marsh_marigold", include_str!("../../../recipes/marsh_marigold.toml")),
    ("bulrush", include_str!("../../../recipes/bulrush.toml")),
    ("garden_tulip", include_str!("../../../recipes/garden_tulip.toml")),
    ("wild_daffodil", include_str!("../../../recipes/wild_daffodil.toml")),
    ("snowdrop", include_str!("../../../recipes/snowdrop.toml")),
    ("garden_lupin", include_str!("../../../recipes/garden_lupin.toml")),
    ("common_yarrow", include_str!("../../../recipes/common_yarrow.toml")),
    ("red_clover", include_str!("../../../recipes/red_clover.toml")),
    ("meadow_buttercup", include_str!("../../../recipes/meadow_buttercup.toml")),
    ("garden_strawberry", include_str!("../../../recipes/garden_strawberry.toml")),
    ("barley", include_str!("../../../recipes/barley.toml")),
    ("sugarcane", include_str!("../../../recipes/sugarcane.toml")),
    ("papyrus", include_str!("../../../recipes/papyrus.toml")),
    ("ostrich_fern", include_str!("../../../recipes/ostrich_fern.toml")),
    ("field_horsetail", include_str!("../../../recipes/field_horsetail.toml")),
    ("porcini", include_str!("../../../recipes/porcini.toml")),
    ("holm_oak", include_str!("../../../recipes/holm_oak.toml")),
    ("aleppo_pine", include_str!("../../../recipes/aleppo_pine.toml")),
    ("common_fig", include_str!("../../../recipes/common_fig.toml")),
    ("royal_palm", include_str!("../../../recipes/royal_palm.toml")),
    ("african_oil_palm", include_str!("../../../recipes/african_oil_palm.toml")),
    ("papaya", include_str!("../../../recipes/papaya.toml")),
    ("frangipani", include_str!("../../../recipes/frangipani.toml")),
    ("bougainvillea", include_str!("../../../recipes/bougainvillea.toml")),
    ("sago_palm", include_str!("../../../recipes/sago_palm.toml")),
    ("quiver_tree", include_str!("../../../recipes/quiver_tree.toml")),
    ("sugar_maple", include_str!("../../../recipes/sugar_maple.toml")),
    ("northern_red_oak", include_str!("../../../recipes/northern_red_oak.toml")),
    ("horse_chestnut", include_str!("../../../recipes/horse_chestnut.toml")),
    ("rowan", include_str!("../../../recipes/rowan.toml")),
    ("english_yew", include_str!("../../../recipes/english_yew.toml")),
    ("paper_birch", include_str!("../../../recipes/paper_birch.toml")),
    ("black_locust", include_str!("../../../recipes/black_locust.toml")),
    ("ponderosa_pine", include_str!("../../../recipes/ponderosa_pine.toml")),
    ("giant_sequoia", include_str!("../../../recipes/giant_sequoia.toml")),
    ("coast_redwood", include_str!("../../../recipes/coast_redwood.toml")),
    ("creosote_bush", include_str!("../../../recipes/creosote_bush.toml")),
    ("teddy_bear_cholla", include_str!("../../../recipes/teddy_bear_cholla.toml")),
    ("red_yucca", include_str!("../../../recipes/red_yucca.toml")),
    ("common_thyme", include_str!("../../../recipes/common_thyme.toml")),
    ("garden_sage", include_str!("../../../recipes/garden_sage.toml")),
    ("king_protea", include_str!("../../../recipes/king_protea.toml")),
    ("grass_tree", include_str!("../../../recipes/grass_tree.toml")),
    ("big_bluestem", include_str!("../../../recipes/big_bluestem.toml")),
    ("purple_coneflower", include_str!("../../../recipes/purple_coneflower.toml")),
    ("switchgrass", include_str!("../../../recipes/switchgrass.toml")),
    ("sorghum", include_str!("../../../recipes/sorghum.toml")),
    ("strawberry_tree", include_str!("../../../recipes/strawberry_tree.toml")),
    ("tulip_tree", include_str!("../../../recipes/tulip_tree.toml")),
    ("american_sweetgum", include_str!("../../../recipes/american_sweetgum.toml")),
    ("field_maple", include_str!("../../../recipes/field_maple.toml")),
    ("flowering_dogwood", include_str!("../../../recipes/flowering_dogwood.toml")),
    ("butterfly_bush", include_str!("../../../recipes/butterfly_bush.toml")),
    ("common_broom", include_str!("../../../recipes/common_broom.toml")),
    ("common_gorse", include_str!("../../../recipes/common_gorse.toml")),
    ("lily_of_the_valley", include_str!("../../../recipes/lily_of_the_valley.toml")),
    ("harts_tongue_fern", include_str!("../../../recipes/harts_tongue_fern.toml")),
    ("plantain_lily", include_str!("../../../recipes/plantain_lily.toml")),
    ("common_peony", include_str!("../../../recipes/common_peony.toml")),
    ("oyster_mushroom", include_str!("../../../recipes/oyster_mushroom.toml")),
    ("cacao_tree", include_str!("../../../recipes/cacao_tree.toml")),
    ("areca_palm", include_str!("../../../recipes/areca_palm.toml")),
    ("chinese_hibiscus", include_str!("../../../recipes/chinese_hibiscus.toml")),
    ("ti_plant", include_str!("../../../recipes/ti_plant.toml")),
    ("snake_plant", include_str!("../../../recipes/snake_plant.toml")),
    ("peace_lily", include_str!("../../../recipes/peace_lily.toml")),
    ("flamingo_flower", include_str!("../../../recipes/flamingo_flower.toml")),
    ("cassava", include_str!("../../../recipes/cassava.toml")),
    ("screw_pine", include_str!("../../../recipes/screw_pine.toml")),
    ("nipa_palm", include_str!("../../../recipes/nipa_palm.toml")),
    ("black_spruce", include_str!("../../../recipes/black_spruce.toml")),
    ("green_alder", include_str!("../../../recipes/green_alder.toml")),
    ("bunchberry", include_str!("../../../recipes/bunchberry.toml")),
    ("bearberry", include_str!("../../../recipes/bearberry.toml")),
    ("stemless_gentian", include_str!("../../../recipes/stemless_gentian.toml")),
    ("mountain_arnica", include_str!("../../../recipes/mountain_arnica.toml")),
    ("globeflower", include_str!("../../../recipes/globeflower.toml")),
    ("martagon_lily", include_str!("../../../recipes/martagon_lily.toml")),
    ("hard_fern", include_str!("../../../recipes/hard_fern.toml")),
    ("great_mullein", include_str!("../../../recipes/great_mullein.toml")),
    ("common_pear", include_str!("../../../recipes/common_pear.toml")),
    ("peach_tree", include_str!("../../../recipes/peach_tree.toml")),
    ("almond_tree", include_str!("../../../recipes/almond_tree.toml")),
    ("lemon_tree", include_str!("../../../recipes/lemon_tree.toml")),
    ("pomegranate", include_str!("../../../recipes/pomegranate.toml")),
    ("upland_cotton", include_str!("../../../recipes/upland_cotton.toml")),
    ("soybean", include_str!("../../../recipes/soybean.toml")),
    ("oilseed_rape", include_str!("../../../recipes/oilseed_rape.toml")),
    ("common_oat", include_str!("../../../recipes/common_oat.toml")),
    ("garden_lettuce", include_str!("../../../recipes/garden_lettuce.toml")),
    ("red_raspberry", include_str!("../../../recipes/red_raspberry.toml")),
    ("highbush_blueberry", include_str!("../../../recipes/highbush_blueberry.toml")),
    ("water_tupelo", include_str!("../../../recipes/water_tupelo.toml")),
    ("black_mangrove", include_str!("../../../recipes/black_mangrove.toml")),
    ("sea_holly", include_str!("../../../recipes/sea_holly.toml")),
    ("sea_thrift", include_str!("../../../recipes/sea_thrift.toml")),
    ("smooth_cordgrass", include_str!("../../../recipes/smooth_cordgrass.toml")),
    ("common_glasswort", include_str!("../../../recipes/common_glasswort.toml")),
    ("bladder_wrack", include_str!("../../../recipes/bladder_wrack.toml")),
    ("broadleaf_arrowhead", include_str!("../../../recipes/broadleaf_arrowhead.toml")),
    ("purple_loosestrife", include_str!("../../../recipes/purple_loosestrife.toml")),
    ("meadowsweet", include_str!("../../../recipes/meadowsweet.toml")),
    ("royal_fern", include_str!("../../../recipes/royal_fern.toml")),
    ("japanese_cedar", include_str!("../../../recipes/japanese_cedar.toml")),
    ("hinoki_cypress", include_str!("../../../recipes/hinoki_cypress.toml")),
    ("camphor_tree", include_str!("../../../recipes/camphor_tree.toml")),
    ("japanese_zelkova", include_str!("../../../recipes/japanese_zelkova.toml")),
    ("empress_tree", include_str!("../../../recipes/empress_tree.toml")),
    ("moso_bamboo", include_str!("../../../recipes/moso_bamboo.toml")),
    ("tea_plant", include_str!("../../../recipes/tea_plant.toml")),
    ("kaempfer_azalea", include_str!("../../../recipes/kaempfer_azalea.toml")),
    ("heavenly_bamboo", include_str!("../../../recipes/heavenly_bamboo.toml")),
    ("eulalia_grass", include_str!("../../../recipes/eulalia_grass.toml")),
    ("garden_chrysanthemum", include_str!("../../../recipes/garden_chrysanthemum.toml")),
    ("shiitake", include_str!("../../../recipes/shiitake.toml")),
    ("red_and_green_kangaroo_paw", include_str!("../../../recipes/red_and_green_kangaroo_paw.toml")),
    ("red_hot_poker", include_str!("../../../recipes/red_hot_poker.toml")),
    ("new_zealand_flax", include_str!("../../../recipes/new_zealand_flax.toml")),
    ("cape_aloe", include_str!("../../../recipes/cape_aloe.toml")),
    ("crimson_bottlebrush", include_str!("../../../recipes/crimson_bottlebrush.toml")),
    ("snow_gum", include_str!("../../../recipes/snow_gum.toml")),
    ("golden_wattle", include_str!("../../../recipes/golden_wattle.toml")),
    ("sausage_tree", include_str!("../../../recipes/sausage_tree.toml")),
    ("antarctic_beech", include_str!("../../../recipes/antarctic_beech.toml")),
    ("fever_tree", include_str!("../../../recipes/fever_tree.toml")),
    ("monkey_puzzle", include_str!("../../../recipes/monkey_puzzle.toml")),
    ("norfolk_island_pine", include_str!("../../../recipes/norfolk_island_pine.toml")),
    ("avocado_tree", include_str!("../../../recipes/avocado_tree.toml")),
    ("silk_floss_tree", include_str!("../../../recipes/silk_floss_tree.toml")),
    ("pink_trumpet_tree", include_str!("../../../recipes/pink_trumpet_tree.toml")),
    ("acai_palm", include_str!("../../../recipes/acai_palm.toml")),
    ("brazil_nut_tree", include_str!("../../../recipes/brazil_nut_tree.toml")),
    ("yerba_mate", include_str!("../../../recipes/yerba_mate.toml")),
    ("giant_water_lily", include_str!("../../../recipes/giant_water_lily.toml")),
    ("giant_rhubarb", include_str!("../../../recipes/giant_rhubarb.toml")),
    ("blue_passionflower", include_str!("../../../recipes/blue_passionflower.toml")),
    ("frailejon", include_str!("../../../recipes/frailejon.toml")),
    ("queen_of_the_andes", include_str!("../../../recipes/queen_of_the_andes.toml")),
    ("quinoa", include_str!("../../../recipes/quinoa.toml")),
    ("neem", include_str!("../../../recipes/neem.toml")),
    ("sacred_fig", include_str!("../../../recipes/sacred_fig.toml")),
    ("teak_tree", include_str!("../../../recipes/teak_tree.toml")),
    ("tamarind_tree", include_str!("../../../recipes/tamarind_tree.toml")),
    ("royal_poinciana", include_str!("../../../recipes/royal_poinciana.toml")),
    ("golden_shower_tree", include_str!("../../../recipes/golden_shower_tree.toml")),
    ("rubber_tree", include_str!("../../../recipes/rubber_tree.toml")),
    ("durian_tree", include_str!("../../../recipes/durian_tree.toml")),
    ("arabian_jasmine", include_str!("../../../recipes/arabian_jasmine.toml")),
    ("turmeric", include_str!("../../../recipes/turmeric.toml")),
    ("holy_basil", include_str!("../../../recipes/holy_basil.toml")),
    ("rangoon_creeper", include_str!("../../../recipes/rangoon_creeper.toml")),
    ("cedar_of_lebanon", include_str!("../../../recipes/cedar_of_lebanon.toml")),
    ("oriental_plane", include_str!("../../../recipes/oriental_plane.toml")),
    ("pistachio_tree", include_str!("../../../recipes/pistachio_tree.toml")),
    ("judas_tree", include_str!("../../../recipes/judas_tree.toml")),
    ("white_mulberry", include_str!("../../../recipes/white_mulberry.toml")),
    ("saxaul", include_str!("../../../recipes/saxaul.toml")),
    ("caper_bush", include_str!("../../../recipes/caper_bush.toml")),
    ("lavender_cotton", include_str!("../../../recipes/lavender_cotton.toml")),
    ("giant_fennel", include_str!("../../../recipes/giant_fennel.toml")),
    ("bear_breeches", include_str!("../../../recipes/bear_breeches.toml")),
    ("sea_squill", include_str!("../../../recipes/sea_squill.toml")),
    ("bearded_iris", include_str!("../../../recipes/bearded_iris.toml")),
    ("bristlecone_pine", include_str!("../../../recipes/bristlecone_pine.toml")),
    ("eastern_white_pine", include_str!("../../../recipes/eastern_white_pine.toml")),
    ("sitka_spruce", include_str!("../../../recipes/sitka_spruce.toml")),
    ("eastern_redbud", include_str!("../../../recipes/eastern_redbud.toml")),
    ("shagbark_hickory", include_str!("../../../recipes/shagbark_hickory.toml")),
    ("pacific_madrone", include_str!("../../../recipes/pacific_madrone.toml")),
    ("mountain_laurel", include_str!("../../../recipes/mountain_laurel.toml")),
    ("staghorn_sumac", include_str!("../../../recipes/staghorn_sumac.toml")),
    ("salal", include_str!("../../../recipes/salal.toml")),
    ("black_eyed_susan", include_str!("../../../recipes/black_eyed_susan.toml")),
    ("common_milkweed", include_str!("../../../recipes/common_milkweed.toml")),
    ("california_poppy", include_str!("../../../recipes/california_poppy.toml")),
    ("chili_pepper", include_str!("../../../recipes/chili_pepper.toml")),
    ("aubergine", include_str!("../../../recipes/aubergine.toml")),
    ("bulb_onion", include_str!("../../../recipes/bulb_onion.toml")),
    ("garden_carrot", include_str!("../../../recipes/garden_carrot.toml")),
    ("garden_pea", include_str!("../../../recipes/garden_pea.toml")),
    ("runner_bean", include_str!("../../../recipes/runner_bean.toml")),
    ("watermelon_vine", include_str!("../../../recipes/watermelon_vine.toml")),
    ("common_hop", include_str!("../../../recipes/common_hop.toml")),
    ("common_flax", include_str!("../../../recipes/common_flax.toml")),
    ("peanut_plant", include_str!("../../../recipes/peanut_plant.toml")),
    ("cucumber_vine", include_str!("../../../recipes/cucumber_vine.toml")),
    ("beetroot", include_str!("../../../recipes/beetroot.toml")),
    ("persimmon_tree", include_str!("../../../recipes/persimmon_tree.toml")),
    ("loquat_tree", include_str!("../../../recipes/loquat_tree.toml")),
    ("crape_myrtle", include_str!("../../../recipes/crape_myrtle.toml")),
    ("jackfruit_tree", include_str!("../../../recipes/jackfruit_tree.toml")),
    ("lychee_tree", include_str!("../../../recipes/lychee_tree.toml")),
    ("dawn_redwood", include_str!("../../../recipes/dawn_redwood.toml")),
    ("japanese_apricot", include_str!("../../../recipes/japanese_apricot.toml")),
    ("chinese_elm", include_str!("../../../recipes/chinese_elm.toml")),
    ("katsura_tree", include_str!("../../../recipes/katsura_tree.toml")),
    ("tiger_lily", include_str!("../../../recipes/tiger_lily.toml")),
    ("ginger_plant", include_str!("../../../recipes/ginger_plant.toml")),
    ("tropical_pitcher_plant", include_str!("../../../recipes/tropical_pitcher_plant.toml")),
    ("kauri_tree", include_str!("../../../recipes/kauri_tree.toml")),
    ("new_zealand_cabbage_tree", include_str!("../../../recipes/new_zealand_cabbage_tree.toml")),
    ("pohutukawa_tree", include_str!("../../../recipes/pohutukawa_tree.toml")),
    ("macadamia_tree", include_str!("../../../recipes/macadamia_tree.toml")),
    ("queensland_bottle_tree", include_str!("../../../recipes/queensland_bottle_tree.toml")),
    ("paperbark_tree", include_str!("../../../recipes/paperbark_tree.toml")),
    ("saw_banksia", include_str!("../../../recipes/saw_banksia.toml")),
    ("new_south_wales_waratah", include_str!("../../../recipes/new_south_wales_waratah.toml")),
    ("river_red_gum", include_str!("../../../recipes/river_red_gum.toml")),
    ("red_tussock", include_str!("../../../recipes/red_tussock.toml")),
    ("soft_spinifex", include_str!("../../../recipes/soft_spinifex.toml")),
    ("nikau_palm", include_str!("../../../recipes/nikau_palm.toml")),
    ("welwitschia", include_str!("../../../recipes/welwitschia.toml")),
    ("desert_rose", include_str!("../../../recipes/desert_rose.toml")),
    ("frankincense_tree", include_str!("../../../recipes/frankincense_tree.toml")),
    ("argan_tree", include_str!("../../../recipes/argan_tree.toml")),
    ("marula_tree", include_str!("../../../recipes/marula_tree.toml")),
    ("african_tulip_tree", include_str!("../../../recipes/african_tulip_tree.toml")),
    ("shea_tree", include_str!("../../../recipes/shea_tree.toml")),
    ("living_stones", include_str!("../../../recipes/living_stones.toml")),
    ("pearl_millet", include_str!("../../../recipes/pearl_millet.toml")),
    ("spekboom", include_str!("../../../recipes/spekboom.toml")),
    ("calla_lily", include_str!("../../../recipes/calla_lily.toml")),
    ("african_lily", include_str!("../../../recipes/african_lily.toml")),
    ("lords_and_ladies", include_str!("../../../recipes/lords_and_ladies.toml")),
    ("herb_paris", include_str!("../../../recipes/herb_paris.toml")),
    ("solomons_seal", include_str!("../../../recipes/solomons_seal.toml")),
    ("snakes_head_fritillary", include_str!("../../../recipes/snakes_head_fritillary.toml")),
    ("cow_parsley", include_str!("../../../recipes/cow_parsley.toml")),
    ("common_hogweed", include_str!("../../../recipes/common_hogweed.toml")),
    ("common_comfrey", include_str!("../../../recipes/common_comfrey.toml")),
    ("wild_teasel", include_str!("../../../recipes/wild_teasel.toml")),
    ("greater_burdock", include_str!("../../../recipes/greater_burdock.toml")),
    ("autumn_crocus", include_str!("../../../recipes/autumn_crocus.toml")),
    ("cowslip", include_str!("../../../recipes/cowslip.toml")),
    ("lady_fern", include_str!("../../../recipes/lady_fern.toml")),
    ("spider_plant", include_str!("../../../recipes/spider_plant.toml")),
    ("jade_plant", include_str!("../../../recipes/jade_plant.toml")),
    ("zz_plant", include_str!("../../../recipes/zz_plant.toml")),
    ("fiddle_leaf_fig", include_str!("../../../recipes/fiddle_leaf_fig.toml")),
    ("weeping_fig", include_str!("../../../recipes/weeping_fig.toml")),
    ("cast_iron_plant", include_str!("../../../recipes/cast_iron_plant.toml")),
    ("african_violet", include_str!("../../../recipes/african_violet.toml")),
    ("christmas_cactus", include_str!("../../../recipes/christmas_cactus.toml")),
    ("poinsettia", include_str!("../../../recipes/poinsettia.toml")),
    ("dwarf_umbrella_tree", include_str!("../../../recipes/dwarf_umbrella_tree.toml")),
    ("red_edged_dracaena", include_str!("../../../recipes/red_edged_dracaena.toml")),
    ("prayer_plant", include_str!("../../../recipes/prayer_plant.toml")),
    ("parasol_mushroom", include_str!("../../../recipes/parasol_mushroom.toml")),
    ("shaggy_ink_cap", include_str!("../../../recipes/shaggy_ink_cap.toml")),
    ("common_morel", include_str!("../../../recipes/common_morel.toml")),
    ("common_puffball", include_str!("../../../recipes/common_puffball.toml")),
    ("turkey_tail", include_str!("../../../recipes/turkey_tail.toml")),
    ("tinder_fungus", include_str!("../../../recipes/tinder_fungus.toml")),
    ("honey_fungus", include_str!("../../../recipes/honey_fungus.toml")),
    ("velvet_shank", include_str!("../../../recipes/velvet_shank.toml")),
    ("fairy_ring_mushroom", include_str!("../../../recipes/fairy_ring_mushroom.toml")),
    ("golden_coral_fungus", include_str!("../../../recipes/golden_coral_fungus.toml")),
    ("old_mans_beard_lichen", include_str!("../../../recipes/old_mans_beard_lichen.toml")),
    ("common_greenshield_lichen", include_str!("../../../recipes/common_greenshield_lichen.toml")),
    ("apricot_tree", include_str!("../../../recipes/apricot_tree.toml")),
    ("quince_tree", include_str!("../../../recipes/quince_tree.toml")),
    ("persian_silk_tree", include_str!("../../../recipes/persian_silk_tree.toml")),
    ("russian_olive", include_str!("../../../recipes/russian_olive.toml")),
    ("persian_ironwood", include_str!("../../../recipes/persian_ironwood.toml")),
    ("saffron_crocus", include_str!("../../../recipes/saffron_crocus.toml")),
    ("common_hyacinth", include_str!("../../../recipes/common_hyacinth.toml")),
    ("crown_imperial", include_str!("../../../recipes/crown_imperial.toml")),
    ("foxtail_lily", include_str!("../../../recipes/foxtail_lily.toml")),
    ("love_in_a_mist", include_str!("../../../recipes/love_in_a_mist.toml")),
    ("chickpea_plant", include_str!("../../../recipes/chickpea_plant.toml")),
    ("alfalfa", include_str!("../../../recipes/alfalfa.toml")),
    ("guava_tree", include_str!("../../../recipes/guava_tree.toml")),
    ("cashew_tree", include_str!("../../../recipes/cashew_tree.toml")),
    ("mahogany_tree", include_str!("../../../recipes/mahogany_tree.toml")),
    ("balsa_tree", include_str!("../../../recipes/balsa_tree.toml")),
    ("calabash_tree", include_str!("../../../recipes/calabash_tree.toml")),
    ("walking_palm", include_str!("../../../recipes/walking_palm.toml")),
    ("vanilla_orchid", include_str!("../../../recipes/vanilla_orchid.toml")),
    ("garden_dahlia", include_str!("../../../recipes/garden_dahlia.toml")),
    ("aztec_marigold", include_str!("../../../recipes/aztec_marigold.toml")),
    ("common_morning_glory", include_str!("../../../recipes/common_morning_glory.toml")),
    ("hardy_fuchsia", include_str!("../../../recipes/hardy_fuchsia.toml")),
    ("sweet_potato", include_str!("../../../recipes/sweet_potato.toml")),
    ("yellow_palo_verde", include_str!("../../../recipes/yellow_palo_verde.toml")),
    ("honey_mesquite", include_str!("../../../recipes/honey_mesquite.toml")),
    ("soaptree_yucca", include_str!("../../../recipes/soaptree_yucca.toml")),
    ("pecan_tree", include_str!("../../../recipes/pecan_tree.toml")),
    ("wild_bergamot", include_str!("../../../recipes/wild_bergamot.toml")),
    ("prairie_blazing_star", include_str!("../../../recipes/prairie_blazing_star.toml")),
    ("compass_plant", include_str!("../../../recipes/compass_plant.toml")),
    ("little_bluestem", include_str!("../../../recipes/little_bluestem.toml")),
    ("blue_grama", include_str!("../../../recipes/blue_grama.toml")),
    ("great_white_trillium", include_str!("../../../recipes/great_white_trillium.toml")),
    ("eastern_skunk_cabbage", include_str!("../../../recipes/eastern_skunk_cabbage.toml")),
    ("desert_marigold", include_str!("../../../recipes/desert_marigold.toml")),
    ("globe_artichoke", include_str!("../../../recipes/globe_artichoke.toml")),
    ("garden_asparagus", include_str!("../../../recipes/garden_asparagus.toml")),
    ("leek", include_str!("../../../recipes/leek.toml")),
    ("garden_rhubarb", include_str!("../../../recipes/garden_rhubarb.toml")),
    ("broad_bean", include_str!("../../../recipes/broad_bean.toml")),
    ("dill", include_str!("../../../recipes/dill.toml")),
    ("garden_parsley", include_str!("../../../recipes/garden_parsley.toml")),
    ("peppermint", include_str!("../../../recipes/peppermint.toml")),
    ("chives", include_str!("../../../recipes/chives.toml")),
    ("borage", include_str!("../../../recipes/borage.toml")),
    ("garden_nasturtium", include_str!("../../../recipes/garden_nasturtium.toml")),
    ("garden_radish", include_str!("../../../recipes/garden_radish.toml")),
    ("mangosteen_tree", include_str!("../../../recipes/mangosteen_tree.toml")),
    ("rambutan_tree", include_str!("../../../recipes/rambutan_tree.toml")),
    ("candlenut_tree", include_str!("../../../recipes/candlenut_tree.toml")),
    ("noni_shrub", include_str!("../../../recipes/noni_shrub.toml")),
    ("betel_palm", include_str!("../../../recipes/betel_palm.toml")),
    ("sago_starch_palm", include_str!("../../../recipes/sago_starch_palm.toml")),
    ("black_pepper_vine", include_str!("../../../recipes/black_pepper_vine.toml")),
    ("cardamom_plant", include_str!("../../../recipes/cardamom_plant.toml")),
    ("lemongrass", include_str!("../../../recipes/lemongrass.toml")),
    ("pandan_plant", include_str!("../../../recipes/pandan_plant.toml")),
    ("titan_arum", include_str!("../../../recipes/titan_arum.toml")),
    ("ylang_ylang_tree", include_str!("../../../recipes/ylang_ylang_tree.toml")),
    ("white_oak", include_str!("../../../recipes/white_oak.toml")),
    ("norway_maple", include_str!("../../../recipes/norway_maple.toml")),
    ("wild_service_tree", include_str!("../../../recipes/wild_service_tree.toml")),
    ("bird_cherry", include_str!("../../../recipes/bird_cherry.toml")),
    ("lombardy_poplar", include_str!("../../../recipes/lombardy_poplar.toml")),
    ("balsam_fir", include_str!("../../../recipes/balsam_fir.toml")),
    ("eastern_hemlock", include_str!("../../../recipes/eastern_hemlock.toml")),
    ("witch_hazel", include_str!("../../../recipes/witch_hazel.toml")),
    ("saucer_magnolia", include_str!("../../../recipes/saucer_magnolia.toml")),
    ("paperbark_maple", include_str!("../../../recipes/paperbark_maple.toml")),
    ("sweet_mock_orange", include_str!("../../../recipes/sweet_mock_orange.toml")),
    ("firethorn", include_str!("../../../recipes/firethorn.toml")),
    ("bleeding_heart", include_str!("../../../recipes/bleeding_heart.toml")),
    ("cherry_laurel", include_str!("../../../recipes/cherry_laurel.toml")),
    ("common_columbine", include_str!("../../../recipes/common_columbine.toml")),
    ("common_hollyhock", include_str!("../../../recipes/common_hollyhock.toml")),
    ("cornelian_cherry", include_str!("../../../recipes/cornelian_cherry.toml")),
    ("deodar_cedar", include_str!("../../../recipes/deodar_cedar.toml")),
    ("eastern_red_cedar", include_str!("../../../recipes/eastern_red_cedar.toml")),
    ("garden_delphinium", include_str!("../../../recipes/garden_delphinium.toml")),
    ("japanese_barberry", include_str!("../../../recipes/japanese_barberry.toml")),
    ("lenten_rose", include_str!("../../../recipes/lenten_rose.toml")),
    ("live_oak", include_str!("../../../recipes/live_oak.toml")),
    ("red_maple", include_str!("../../../recipes/red_maple.toml")),
    // Stones, corals and other things that lie about in nature
    ("basalt_columns", include_str!("../../../recipes/basalt_columns.toml")),
    ("brain_coral", include_str!("../../../recipes/brain_coral.toml")),
    ("driftwood", include_str!("../../../recipes/driftwood.toml")),
    ("drystone_wall", include_str!("../../../recipes/drystone_wall.toml")),
    ("hoodoo", include_str!("../../../recipes/hoodoo.toml")),
    ("limestone_cliff", include_str!("../../../recipes/limestone_cliff.toml")),
    ("mossy_boulder", include_str!("../../../recipes/mossy_boulder.toml")),
    ("river_stones", include_str!("../../../recipes/river_stones.toml")),
    ("sandstone_arch", include_str!("../../../recipes/sandstone_arch.toml")),
    ("scree", include_str!("../../../recipes/scree.toml")),
    ("sea_stack", include_str!("../../../recipes/sea_stack.toml")),
    ("slate_outcrop", include_str!("../../../recipes/slate_outcrop.toml")),
    ("staghorn_coral", include_str!("../../../recipes/staghorn_coral.toml")),
    ("stalagmites", include_str!("../../../recipes/stalagmites.toml")),
    ("termite_mound", include_str!("../../../recipes/termite_mound.toml")),
];

/// One representative flagship species from each of the 11 botanical families.
pub const GALLERY_SPECIES: &[&str] = &[
    "english_oak",
    "norway_spruce",
    "coconut_palm",
    "sword_fern",
    "rhododendron",
    "wisteria_vine",
    "giant_bamboo",
    "sunflower",
    "saguaro_cactus",
    "amanita_mushroom",
    "weathered_snag",
];

pub fn list_builtin_ids() -> Vec<&'static str> {
    BUILTIN_RECIPES.iter().map(|(id, _)| *id).collect()
}

pub fn load_builtin(id: &str) -> Result<SpeciesRecipe> {
    let (_, src) = BUILTIN_RECIPES
        .iter()
        .find(|(k, _)| *k == id)
        .with_context(|| format!("Unknown built-in species '{id}'"))?;
    SpeciesRecipe::from_toml(src).with_context(|| format!("Failed to parse built-in '{id}'"))
}

pub fn load_all_builtin() -> Result<Vec<SpeciesRecipe>> {
    use rayon::prelude::*;
    BUILTIN_RECIPES
        .par_iter()
        .map(|(id, src)| {
            SpeciesRecipe::from_toml(src).with_context(|| format!("Failed to parse '{id}'"))
        })
        .collect()
}

/// Two plants of each way to build one, for tests that grow what they look at. All of them if `SYLVA_ALL` is set.
pub fn load_kinds() -> Result<Vec<SpeciesRecipe>> {
    let all = load_all_builtin()?;
    if std::env::var_os("SYLVA_ALL").is_some() {
        return Ok(all);
    }
    let mut kinds = std::collections::BTreeMap::<_, Vec<SpeciesRecipe>>::new();
    for r in all {
        kinds.entry(format!("{:?}", r.solver)).or_default().push(r);
    }
    let two = |mut k: Vec<SpeciesRecipe>| {
        let middle = k.len() / 2;
        [k.swap_remove(middle)].into_iter().chain(k.into_iter().next())
    };
    Ok(kinds.into_values().flat_map(two).collect())
}

pub fn load_from_path_or_id(spec: &str) -> Result<SpeciesRecipe> {
    let p = Path::new(spec);
    if p.is_file() {
        let text = std::fs::read_to_string(p)
            .with_context(|| format!("Failed to read recipe {}", p.display()))?;
        return SpeciesRecipe::from_toml_in(&text, p.parent())
            .with_context(|| format!("Failed to parse recipe {}", p.display()));
    }
    load_builtin(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whoever starts from a built-in recipe should not be greeted by warnings.
    #[test]
    fn built_in_recipes_have_no_values_that_nothing_reads() {
        let idle: Vec<String> = load_all_builtin().unwrap().iter().flat_map(|r| r.unread_values().into_iter().map(|v| format!("{} {}{}", r.id, v.0, v.1)).collect::<Vec<_>>()).collect();
        assert!(idle.is_empty(), "{} of them:\n{}", idle.len(), idle.join("\n"));
    }

    #[test]
    fn all_recipes_parse_and_cover_13_families() {
        let all = load_all_builtin().expect("all recipes parse");
        assert_eq!(all.len(), 563, "Expected 563 built-in recipes, got {}", all.len());
        let mut fams = std::collections::BTreeSet::new();
        for r in &all {
            fams.insert(r.family.as_str());
        }
        assert_eq!(fams.len(), 13, "Expected 13 families, got {:?}", fams);
        // Fields after a table's header would silently belong to that table.
        let cap = load_builtin("amanita_mushroom").expect("the fly agaric parses").accent_color;
        assert_eq!(cap, Some([0.48, 0.02, 0.015]), "accent_color must stand above the first table");
    }

    #[test]
    fn built_in_recipes_have_the_newest_version() {
        for (id, text) in BUILTIN_RECIPES {
            let table: toml::Table = toml::from_str(text).unwrap();
            let version = table.get("recipe_version").map_or(1, |v| v.as_integer().unwrap());
            assert_eq!(version, i64::from(sylva_core::RECIPE_VERSION), "{id}: a copy of an outdated recipe would start outdated");
        }
    }

    #[test]
    fn english_oak_documented_edits_parse_cleanly() {
        let base = include_str!("../../../recipes/english_oak.toml");
        let snippet = format!(
            "{base}
[[edits]]
op = \"prune_plane\"
lineage = \"0\"
t = 0.62
plane_normal = [0.0, 1.0, 0.0]
spawn_regrowth = true
emit_debris = true

[[edits]]
op = \"force_volume\"
kind = \"topiary_sdf\"
center = [0.0, 5.0, 0.0]
half_extents = [3.5, 3.5, 3.5]

[[edits]]
op = \"guide_spline\"
target_role = \"bough\"
points = [[0.0, 3.0, 0.0], [3.5, 6.5, 0.0]]
strength = 0.6
"
        );
        let parsed = SpeciesRecipe::from_toml(&snippet).expect("documented [[edits]] must parse cleanly");
        assert_eq!(parsed.edits.len(), 3);
    }

    /// The plants that existed when tables in the code moved into the recipes. Later plants choose their own numbers.
    const FIRST: usize = 34;

    /// The recipes took these over from tables in the code; the numbers must be the same to the last bit.
    #[test]
    fn export_fields_hold_what_the_code_used_to_say() {
        for r in load_all_builtin().unwrap() {
            let id = r.id.as_str();
            // An exported recipe says the same.
            let back = SpeciesRecipe::from_toml(&r.to_toml().unwrap()).unwrap();
            assert_eq!((back.is_static, back.wind, back.lod), (r.is_static, r.wind, r.lod), "{id}");
            if !BUILTIN_RECIPES[..FIRST].iter().any(|(first, _)| *first == id) {
                continue;
            }
            assert_eq!(r.is_static, matches!(id, "weathered_snag" | "fallen_log" | "forest_floor_debris" | "agave" | "echeveria_rosette"), "{id}");
            assert_eq!(r.is_tree(), matches!(r.family.as_str(), "broadleaf" | "conifer"), "{id}");
            let wind: [f32; 3] = match r.family.as_str() {
                "broadleaf" | "conifer" => [0.18, 0.45, 0.35],
                "palm" => [0.28, 0.55, 0.45],
                "grass" | "herbaceous" => [0.12, 1.35, 0.55],
                "fern" => [0.10, 0.95, 0.30],
                "shrub" | "vine" => [0.08, 0.85, 0.28],
                _ => [0.0; 3],
            };
            assert_eq!([r.wind.sway, r.wind.rate, r.wind.gust].map(f32::to_bits), wind.map(f32::to_bits), "{id}");
            let small = matches!(r.family.as_str(), "fern" | "fungi" | "grass" | "herbaceous" | "shrub" | "vine");
            for height in [2.4, 2.5, 30.0] {
                assert_eq!(sylva_core::impostor_recommended(&r, height), height >= 2.5 && !small, "{id} at {height} m");
            }
        }
    }
}
