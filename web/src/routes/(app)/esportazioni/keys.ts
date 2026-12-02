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
