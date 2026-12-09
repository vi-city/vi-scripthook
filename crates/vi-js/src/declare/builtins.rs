pub(super) const BUILTIN_TYPES: &str = "\
type GpsDestination =
  | { kind: \"position\"; position: Vector3Like; entity?: Entity | null }
  | { kind: \"blip\"; blip: number }
  | { kind: \"points\"; points: readonly Vector3Like[]; routeOption?: boolean }
  | { kind: \"waypointRecording\" | \"assistedWaypointRecording\"; recordingKey: number; routeOption?: boolean };
type GpsRequest = {
  slot: 0 | 1 | 2 | 3; destination: GpsDestination;
  style?: number; options?: number; flags?: ScriptContextSlotFlags;
};
type AnimationVectorEntry = { index: number; channel: 0 | 1 | 2 | 3; value: Vector4 };
type AnimationFloatPairEntry = { index: number; channel: 0 | 1 | 2 | 3; value: Vector2Like };
type AnimationCommandSourceSetting =
  | { slot: 9; value: Vector2Like }
  | { slot: 32; value: Vector3Like }
  | { slot: 10 | 12 | 14 | 16 | 18 | 20 | 22 | 24 | 26 | 28 | 30 | 34 | 38; value: number };
declare const __animationCommandSource: unique symbol;
declare const __animationCommand: unique symbol;
interface AnimationCommandSource {
  readonly [__animationCommandSource]: true;
  isValid(): boolean;
}
interface AnimationCommand {
  readonly [__animationCommand]: true;
  isValid(): boolean;
}
type AnimationRecordEntry = {
  targetHash: number;
  parameterHash: number;
  kind: 0 | 1 | 2 | 3 | 4;
};
interface AnimationRecord {
  isValid(): boolean;
}
type AnimationData = {
  dictionary: number; clip: number; startPhase?: number; scalar14?: number; scalar18?: number;
  tag1C?: number; blendIn?: number; blendOut?: number; duration?: number; options34?: number;
  flags38?: bigint | number; flags40?: bigint | number; flags48?: bigint | number;
  float50?: number; word54?: number; position?: Vector3Like; rotation?: Vector3Like;
  context78?: number; context7C?: number; context80?: number; options84?: number;
  flag88?: boolean; flag89?: boolean; flag8A?: boolean;
};
type KeyedRecordState = { first: number; second: number; flags: number };
type ScopedPlacement = { position: Vector3Like; heading: number };
type VolumeComponent30Data = { position: Vector3Like; key: number; status: boolean };
type KeyedRecordData = { key: number; position: Vector3Like; typeHash: number };
type KeyCodeInfo = { key: number; codes: number[] };
type ScopedRecordQueryResult = { initialized: boolean; value: number; tag: number };
type TaggedParameterKind = 7 | 8 | 10 | 11 | 12 | 13 | 14 | 15;
type TaggedParameterWords<N extends number> = readonly number[] & { readonly length: N };
type TaggedParameterResult =
  | { kind: 7 | 10 | 13; words: TaggedParameterWords<48> }
  | { kind: 8; words: TaggedParameterWords<12> }
  | { kind: 11; words: TaggedParameterWords<8> }
  | { kind: 12; words: TaggedParameterWords<20> }
  | { kind: 14; words: TaggedParameterWords<16> }
  | { kind: 15; words: TaggedParameterWords<2> };
type ScriptContextFlagGroup = { flags64: bigint; flags32: number };
type ScriptContextSlotFlags = {
  flags: number;
  groups: readonly [ScriptContextFlagGroup, ScriptContextFlagGroup, ScriptContextFlagGroup];
  extraFlags: number;
};
type UiQueueMessage = { eventHash: number; detail: number };
type SharedState24 = { dword0: number; dword4: number; dword8: number };
type WorldSample = { position: Vector3Like; angleDegrees: number };
type EmergentEntryData = {
  position: Vector3Like; headingDegrees: number; word20: number; word24: bigint; word32: bigint;
  byte40: number; flags: [boolean, boolean, boolean, boolean]; state: number; durationSeconds: number;
};
type FactionTraceInfo = {
  key: number; relatedEntity: Entity | null; traceType: number; entryIds: number[]; position: Vector3Like;
  value56: number; value60: number; flag64: boolean; flag65: boolean;
  elapsedTicks68: number; elapsedTicks72: number; dword76: number; byte80: number;
};
type CombatContextData = {
  position: Vector3Like; mode: number; scalar20: number; scalar40: number;
  words: { [byteOffset: number]: number };
  entries80: number[]; entries88: number[]; entries104: number[];
};
type VariantRegistryArrays = { entries0: number[]; entries8: number[]; entries16: number[] };
type OutfitItemCounters = { category8: number; category12: number; category16: number; category20: number };
type OutfitCollectionCounts = OutfitItemCounters & { items: Array<{ entryId: number; word4: number }> };
type NetworkRecordDetails = {
  recordId: number; text8: string; text16: string; text24: string; formattedPrice: string; formattedBasePrice: string;
  saleEndDate: bigint; inUserCollection: boolean; hasProductId: boolean; specialRecord: boolean;
};
type ItemInteractionStartParameters = {
  interactionKey: number; cachedInteractionId: number; dword12: number; dword52: number;
  options: readonly [byte62: number, byte63: number, byte64: number, byte65: number, byte66: number];
};
type SpatialContextPositions = { primary: Vector3Like; secondary: Vector3Like };
type InteractionActionSettings = {
  fields: readonly [dword0: number, dword4: number, dword8: number, dword12: number]; text: string | null;
};
type VehicleManagementEventData = {
  actionType: number; actionSubtype: number; vehicleName: number; vehicleLabels: readonly number[];
};
type UiStateEventData = {
  uiType: number; uiSubtype: number; objectNames: readonly number[]; objectTextNames: readonly number[];
  navigationId: bigint | number;
};
type CameraStateRecord = readonly [float0: number, float4: number, float8: number, floatC: number, float10: number, float14: number, float18: number, float1C: number];
type SkyCameraSwitchParameters = {
  origin: Vector3Like; destination: Vector3Like; sourceModelKey: bigint | number; destinationModelKey: bigint | number;
  float30: number; byte34: number; byte35: number; options: number; switchType: number;
};
declare const __gameType: unique symbol;
/**
 * What tells a value of one of the game's types from a plain string, and from a value of another type. It is there
 * for the editor only: when a script runs, the value is the string a command gave.
 */
type GameType<Name extends string> = { readonly [__gameType]: { readonly [Key in Name]: true } };
";

pub(super) const SPATIAL_RECORD_QUERY: &str = "\
type SpatialVolumeRequirement = { volume: VolumeHandle; flag8?: boolean };
type SpatialVolumePreference = SpatialVolumeRequirement & { weight: number };
type SpatialRecordQuery = {
  position: Vector3Like; direction?: Vector4; referencePosition?: Vector3Like; radius?: number;
  maxResults?: number; searchFlags?: number; filterFlags?: number; distanceWeight?: number;
  headingToleranceDegrees?: number; flag112?: boolean; scalar116?: number;
  options120?: readonly [boolean, boolean, boolean, boolean];
  categoryFlagsA?: number; categoryFlagsB?: number; tagFlagsA?: bigint | number; tagFlagsB?: bigint | number;
  traitFlagsA?: number; traitFlagsB?: number; extraFlagsA?: number; extraFlagsB?: number;
  locationKey?: bigint | number; scalar176?: number; flag180?: boolean; flag181?: boolean;
  volumeRequirements?: readonly SpatialVolumeRequirement[]; volumePreferences?: readonly SpatialVolumePreference[];
};
";

pub(super) const NETWORK_ENTRY_GROUP_DETAILS: &str = "\
type NetworkEntryGroupItem = { key: number; kind: number; text: string; value16: bigint };
type NetworkEntryGroupDetails = {
  entryId: Guid128 | null; primaryText: [string, string, string, string] | null;
  hash48: bigint; hash56: bigint; hash64: number; hash68: number;
  items: NetworkEntryGroupItem[]; words: Record<80 | 84 | 88 | 92 | 96 | 100 | 104 | 108 | 112 | 116 | 120 | 124 | 128, number>;
  byte132: number;
};
";
