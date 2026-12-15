/** I filtri di un elenco, con gli stessi nomi nell'indirizzo della pagina e nell'API. */
export const LIST_KEYS = [
	'legal_entity_id',
	'section_id',
	'season_id',
	'space_id',
	'affiliation_body_id',
	'cash_account_id',
	'tag_id',
	'cost_center_id',
	'source',
	'direction',
	'method',
	'party_id',
	'category',
	'amount_min',
	'amount_max',
	'matched',
	'has_document',
	'notified',
	'from',
	'to',
	'year',
	'relationship_type_id',
	'volunteer_engagements',
	'q',
	'columns',
	'sort'
] as const;
export type ListKey = (typeof LIST_KEYS)[number];

/** I sì/no: nell'indirizzo 1 e 0 (gli interruttori della barra dei filtri), nell'API true e false. */
export const BOOL_KEYS: ListKey[] = [
	'volunteer_engagements',
	'matched',
	'has_document',
	'notified'
];
/** Gli importi: nell'indirizzo in euro (come nella prima nota), nell'API in centesimi. */
export const CENTS_KEYS: ListKey[] = ['amount_min', 'amount_max'];
