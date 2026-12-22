<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import ArchiveIcon from '@lucide/svelte/icons/archive';
	import ArrowDownUpIcon from '@lucide/svelte/icons/arrow-down-up';
	import ArrowLeftRightIcon from '@lucide/svelte/icons/arrow-left-right';
	import BadgeCheckIcon from '@lucide/svelte/icons/badge-check';
	import BookmarkIcon from '@lucide/svelte/icons/bookmark';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CalendarDaysIcon from '@lucide/svelte/icons/calendar-days';
	import CalendarRangeIcon from '@lucide/svelte/icons/calendar-range';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import Columns3Icon from '@lucide/svelte/icons/columns-3';
	import CreditCardIcon from '@lucide/svelte/icons/credit-card';
	import DatabaseBackupIcon from '@lucide/svelte/icons/database-backup';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import FolderIcon from '@lucide/svelte/icons/folder';
	import HandHeartIcon from '@lucide/svelte/icons/hand-heart';
	import LandmarkIcon from '@lucide/svelte/icons/landmark';
	import LayersIcon from '@lucide/svelte/icons/layers';
	import LinkIcon from '@lucide/svelte/icons/link';
	import MapPinIcon from '@lucide/svelte/icons/map-pin';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import ReceiptIcon from '@lucide/svelte/icons/receipt';
	import SaveIcon from '@lucide/svelte/icons/save';
	import SlidersHorizontalIcon from '@lucide/svelte/icons/sliders-horizontal';
	import TagIcon from '@lucide/svelte/icons/tag';
	import TargetIcon from '@lucide/svelte/icons/target';
	import UserIcon from '@lucide/svelte/icons/user';
	import UsersIcon from '@lucide/svelte/icons/users';
	import { api, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import type { FilterField } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import Columns from './columns.svelte';
	import { BOOL_KEYS, CENTS_KEYS, LIST_KEYS, type ListKey } from './keys.js';
	import Templates from './templates.svelte';
	import type { PageProps } from './$types';

	/** Tutte le esportazioni: elenchi pronti con filtri, colonne e ordine, salvabili come modelli;
	 * a parte le esportazioni salvate e il backup. */
	let { data }: PageProps = $props();

	const names: Record<string, () => string> = {
		people: m.exp_list_people,
		parties: m.exp_list_parties,
		members: m.exp_list_members,
		members_book: m.exp_list_members_book,
		enrolled: m.exp_list_enrolled,
		cards: m.exp_list_cards,
		movements: m.exp_list_movements,
		deductions: m.exp_list_deductions,
		section_revenue: m.exp_list_section_revenue,
		rasd_cards: m.exp_list_rasd_cards,
		rasd_activities: m.exp_list_rasd_activities,
		rasd_workers: m.exp_list_rasd_workers,
		injuries: m.exp_list_injuries,
		fiscal_documents: m.exp_list_fiscal_documents,
		fiscal_series: m.exp_list_fiscal_series,
		relationships: m.exp_list_relationships,
		bookings: m.exp_list_bookings,
		query: m.qx_list
	};
	const listName = (code: string) =>
		names[code]?.() ?? data.lists.find((l) => l.code === code)?.label ?? code;

	type Params = Partial<Record<ListKey, string>>;
	function go(query: Record<string, string | undefined>) {
		const q = new URLSearchParams(
			Object.entries(query).filter((e): e is [string, string] => !!e[1])
		);
		// la pagina resta la stessa: fuoco e scorrimento dove sono (es. la maniglia delle colonne)
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		return goto(`${resolve('/(app)/esportazioni')}?${q}`, { replace: true, reset: false });
	}
	const openList = (code: string, params: Params = {}, template = '') =>
		go({ elenco: code, modello: template, ...params });
	const change = (c: Params) =>
		data.list && openList(data.list.code, { ...data.params, ...c }, data.template);

	// i filtri dell'elenco nella barra a pillole, con gli stessi nomi dell'indirizzo e dell'API
	const sources: [string, () => string][] = [
		['payment', m.ledger_source_payment],
		['payment_fee', m.ledger_source_fee],
		['refund', m.ledger_source_refund],
		['compensation', m.ledger_source_compensation],
		['expense_claim', m.ledger_source_claim],
		['expense', m.ledger_source_expense],
		['cash_entry', m.ledger_source_entry],
		['cash_transfer', m.ledger_source_transfer]
	];
	const methods: [string, () => string][] = [
		['cash', m.ledger_method_cash],
		['bank_transfer', m.ledger_method_bank_transfer],
		['pos', m.ledger_method_pos],
		['card', m.ledger_method_card],
		['paypal', m.payment_method_paypal],
		['check', m.ledger_method_check],
		['voucher', m.ledger_method_voucher],
		['other', m.ledger_method_other]
	];
	const opts = (rows: { id?: string | null; name: string }[]) =>
		rows.filter((r) => r.id).map((r) => ({ value: r.id!, label: r.name }));
	const year = new Date().getFullYear();
	const catalog = $derived.by((): Record<string, FilterField> => {
		const s = data.structure;
		const o = data.options;
		const all: Record<string, FilterField> = {
			legal_entity: {
				key: 'legal_entity_id',
				label: m.ms_entity(),
				icon: LandmarkIcon,
				kind: 'select',
				options: opts(s.legal_entities)
			},
			section: {
				key: 'section_id',
				label: m.exp_col_section(),
				icon: LayersIcon,
				kind: 'select',
				options: opts(s.units)
			},
			season: {
				key: 'season_id',
				label: m.exp_season(),
				icon: CalendarDaysIcon,
				kind: 'select',
				options: opts(s.seasons.map((x) => ({ id: x.id, name: x.code })))
			},
			space: {
				key: 'space_id',
				label: m.exp_space(),
				icon: MapPinIcon,
				kind: 'select',
				options: opts(o.spaces)
			},
			affiliation_body: {
				key: 'affiliation_body_id',
				label: m.exp_affiliation_body(),
				icon: BadgeCheckIcon,
				kind: 'select',
				options: opts(o.bodies)
			},
			cash_account: {
				key: 'cash_account_id',
				label: m.ledger_account(),
				icon: LandmarkIcon,
				kind: 'select',
				nullable: true,
				options: opts(o.accounts)
			},
			tag: {
				key: 'tag_id',
				label: m.ledger_tag(),
				icon: TagIcon,
				kind: 'select',
				nullable: true,
				options: opts(o.tags)
			},
			cost_center: {
				key: 'cost_center_id',
				label: m.ledger_cost_center(),
				icon: TargetIcon,
				kind: 'select',
				nullable: true,
				options: opts(o.centers)
			},
			source: {
				key: 'source',
				label: m.ledger_source(),
				icon: ArrowLeftRightIcon,
				kind: 'select',
				options: sources.map(([value, label]) => ({ value, label: label() }))
			},
			direction: {
				key: 'direction',
				label: m.ledger_direction(),
				icon: ArrowDownUpIcon,
				kind: 'select',
				options: [
					{ value: 'in', label: m.ledger_in() },
					{ value: 'out', label: m.ledger_out() },
					{ value: 'transfer', label: m.ledger_source_transfer() }
				]
			},
			method: {
				key: 'method',
				label: m.ledger_method(),
				icon: CreditCardIcon,
				kind: 'select',
				nullable: true,
				options: methods.map(([value, label]) => ({ value, label: label() }))
			},
			party: {
				key: 'party_id',
				label: m.money_col_subject(),
				icon: UserIcon,
				kind: 'select',
				nullable: true,
				options: opts(o.subjects)
			},
			category: {
				key: 'category',
				label: m.bank_assign_category(),
				icon: FolderIcon,
				kind: 'select',
				nullable: true,
				options: o.categories.map((c) => ({ value: c.code, label: c.name }))
			},
			amount: {
				key: 'amount',
				label: m.lc_amount(),
				icon: EuroIcon,
				kind: 'amount-range',
				params: ['amount_min', 'amount_max']
			},
			matched: { key: 'matched', label: m.lc_bank_matched(), icon: LinkIcon, kind: 'bool' },
			has_document: {
				key: 'has_document',
				label: m.lc_has_document(),
				icon: ReceiptIcon,
				kind: 'bool'
			},
			notified: { key: 'notified', label: m.rasd_notified(), icon: LinkIcon, kind: 'bool' },
			period: {
				key: 'period',
				label: m.staff_period(),
				icon: CalendarRangeIcon,
				kind: 'date-range',
				params: ['from', 'to']
			},
			relationship_type: {
				key: 'relationship_type_id',
				label: m.rel_type(),
				icon: UsersIcon,
				kind: 'select',
				options: opts(o.relationshipTypes)
			},
			year: {
				key: 'year',
				label: m.exp_year(),
				icon: CalendarIcon,
				kind: 'select',
				options: Array.from({ length: 8 }, (_, i) => String(year + 1 - i)).map((v) => ({
					value: v,
					label: v
				}))
			},
			volunteer_engagements: {
				key: 'volunteer_engagements',
				label: m.exp_volunteer_engagements(),
				icon: HandHeartIcon,
				kind: 'bool'
			}
		};
		return all;
	});
	// gli obbligatori non si tolgono dalla barra, si cambiano
	const fields = $derived(
		(data.list?.filters ?? []).flatMap((f) =>
			catalog[f] ? [{ ...catalog[f], fixed: data.list?.required.includes(f) }] : []
		)
	);
	// i filtri obbligatori ancora da scegliere, con i nomi della barra dei filtri
	const missing = $derived(
		data.missing.map((f) => catalog[f]?.label.toLowerCase() ?? f).join(', ')
	);

	const fileUrl = (format: string) =>
		`/api/lists/${data.list?.code}/file?${new URLSearchParams({ ...data.query, format })}`;

	let columnsOpen = $state(false);

	// salvataggio come esportazione
	const opened = $derived(data.exports?.templates.find((t) => t.id === data.template) ?? null);
	let saving = $state(false);
	let form = $state({ name: '', format: 'xlsx', day: null as number | null, recipients: '' });
	function startSave() {
		form = {
			name: opened?.name ?? '',
			format: opened?.format ?? 'xlsx',
			day: opened?.schedule_day ?? null,
			recipients: opened?.recipients.join(', ') ?? ''
		};
		saving = true;
	}
	async function save() {
		if (!data.list) return;
		const body = {
			name: form.name,
			// l'elenco con le scelte fatte è una richiesta, come quelle del costruttore
			dataset: 'query',
			columns: [],
			filters: { q: data.preview.table?.q } as unknown as Record<string, never>,
			format: form.format,
			schedule_day: form.day || null,
			recipients: form.recipients
				.split(/[,;\s]+/)
				.map((r) => r.trim())
				.filter(Boolean)
		} satisfies Schemas['ExportTemplateInput'];
		if (opened) {
			await api(`/export-templates/${opened.id}`, { method: 'PUT', body });
		} else {
			const created = await api<Schemas['Saved']>('/export-templates', { method: 'POST', body });
			await openList(data.list.code, data.params, created.id);
		}
	}

	function open(t: Schemas['ExportTemplate']) {
		// un elenco col suo codice arriva solo da un archivio di prima delle richieste
		if (t.dataset === 'query') {
			const url = `${resolve('/(app)/esportazioni/personalizzata')}?modello=${t.id}`;
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
			return goto(url);
		}
		const params: Params = {};
		for (const k of LIST_KEYS) {
			const v = (t.filters as Record<string, unknown>)[k];
			if (v == null || v === '') continue;
			// nell'indirizzo come li scrive la barra dei filtri: 1/0 e euro
			if (BOOL_KEYS.includes(k)) params[k] = String(v) === 'true' ? '1' : '0';
			else if (CENTS_KEYS.includes(k)) params[k] = String(Number(v) / 100);
			else params[k] = String(v);
		}
		if (t.columns.length) params.columns = t.columns.join('|');
		openList(t.dataset, params, t.id);
	}

	const views = $derived([
		...(data.exports ? [{ value: 'salvate', label: m.exp_saved(), icon: BookmarkIcon }] : []),
		...(data.exports ? [{ value: 'backup', label: m.exp_backup(), icon: DatabaseBackupIcon }] : [])
	]);
	const current = $derived(data.view || data.list?.code || '');

	// l'esportazione personalizzata da zero o dalla richiesta di un elenco: prima quello aperto, con
	// le scelte fatte, poi gli altri nell'ordine del catalogo
	const presets = $derived(
		data.lists
			.map((l) => ({
				code: l.code,
				q: (l.code === data.list?.code && data.preview.table?.q) || l.q
			}))
			.sort((a, b) => Number(b.code === data.list?.code) - Number(a.code === data.list?.code))
	);
	const custom = (q?: string) =>
		`${resolve('/(app)/esportazioni/personalizzata')}${q ? `?${new URLSearchParams({ q })}` : ''}`;
</script>

<svelte:head><title>{m.exp_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.exp_title()} description={m.exp_description()}>
	<DropdownMenu.Root>
		<DropdownMenu.Trigger>
			{#snippet child({ props })}
				<Button {...props} variant="outline">
					<SlidersHorizontalIcon data-icon="inline-start" />
					{m.qx_title()}
					<ChevronDownIcon data-icon="inline-end" />
				</Button>
			{/snippet}
		</DropdownMenu.Trigger>
		<DropdownMenu.Content align="end" class="min-w-56">
			<DropdownMenu.Item>
				{#snippet child({ props })}
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- custom() usa resolve() -->
					<a {...props} href={custom()}>
						<PlusIcon />
						{m.qx_from_scratch()}
					</a>
				{/snippet}
			</DropdownMenu.Item>
			{#if presets.length}
				<DropdownMenu.Separator />
				<DropdownMenu.Group>
					<DropdownMenu.GroupHeading>{m.qx_from_list()}</DropdownMenu.GroupHeading>
					{#each presets as { code, q } (code)}
						<DropdownMenu.Item>
							{#snippet child({ props })}
								<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- custom() usa resolve() -->
								<a {...props} href={custom(q)}>{listName(code)}</a>
							{/snippet}
						</DropdownMenu.Item>
					{/each}
				</DropdownMenu.Group>
			{/if}
		</DropdownMenu.Content>
	</DropdownMenu.Root>
	{#if !data.view && data.list}
		<DropdownMenu.Root>
			<DropdownMenu.Trigger disabled={!data.preview.table}>
				{#snippet child({ props })}
					<Button {...props}>
						<FileDownIcon data-icon="inline-start" />
						{m.qx_download()}
						<ChevronDownIcon data-icon="inline-end" />
					</Button>
				{/snippet}
			</DropdownMenu.Trigger>
			<DropdownMenu.Content align="end">
				{#each [['xlsx', 'Excel'], ['csv', 'CSV'], ['pdf', 'PDF']] as [format, name] (format)}
					<DropdownMenu.Item>
						{#snippet child({ props })}
							<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- file dell'API, non una pagina -->
							<a {...props} href={fileUrl(format)} download>{name}</a>
						{/snippet}
					</DropdownMenu.Item>
				{/each}
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	{/if}
</PageHeader>

<div class="grid items-start gap-6 lg:grid-cols-[15rem_minmax(0,1fr)]">
	<Field.Field class="lg:hidden">
		<Field.FieldLabel for="exp-list">{m.exp_lists()}</Field.FieldLabel>
		<Choice
			id="exp-list"
			items={[
				...data.lists.map((l) => ({ value: l.code, label: listName(l.code) })),
				...views.map((v) => ({ value: `vista:${v.value}`, label: v.label }))
			]}
			value={data.view ? `vista:${data.view}` : (data.list?.code ?? '')}
			onchange={(v) => (v.startsWith('vista:') ? go({ vista: v.slice(6) }) : openList(v))}
		/>
	</Field.Field>
	<nav aria-label={m.exp_lists()} class="hidden flex-col gap-1 lg:flex">
		<h2 class="px-2 text-sm font-medium text-muted-foreground">{m.exp_lists()}</h2>
		{#each data.lists as l (l.code)}
			<Button
				variant={l.code === current ? 'secondary' : 'ghost'}
				class="justify-start"
				aria-current={l.code === current ? 'page' : undefined}
				onclick={() => openList(l.code)}
			>
				{listName(l.code)}
			</Button>
		{/each}
		{#if views.length}
			<div class="my-2 border-t"></div>
			{#each views as v (v.value)}
				<Button
					variant={v.value === current ? 'secondary' : 'ghost'}
					class="justify-start"
					aria-current={v.value === current ? 'page' : undefined}
					onclick={() => go({ vista: v.value })}
				>
					<v.icon data-icon="inline-start" />
					{v.label}
				</Button>
			{/each}
		{/if}
	</nav>

	<div class="flex min-w-0 flex-col gap-6">
		{#if data.view === 'salvate' && data.exports}
			<Templates exports={data.exports} {listName} onopen={open} />
		{:else if data.view === 'backup' && data.exports}
			<PageSection title={m.exp_backup()}>
				{#snippet description()}{m.exp_backup_hint()}{/snippet}
				<div class="flex flex-wrap gap-2">
					<Button variant="outline" href="/api/tenant-export" download>
						<ArchiveIcon data-icon="inline-start" />
						{m.exp_backup_all()}
					</Button>
					<Button variant="outline" href="/api/config/export" download>
						<FileDownIcon data-icon="inline-start" />
						{m.exp_backup_config()}
					</Button>
				</div>
			</PageSection>
		{:else if !data.list}
			<EmptyState title={m.exp_no_lists()} />
		{:else}
			<PageSection
				bare
				title={opened ? `${opened.name} · ${listName(data.list.code)}` : listName(data.list.code)}
				count={data.preview.table?.total}
			>
				{#snippet action()}
					<Button
						size="sm"
						variant={columnsOpen ? 'secondary' : 'outline'}
						aria-expanded={columnsOpen}
						disabled={!data.preview.table}
						onclick={() => (columnsOpen = !columnsOpen)}
					>
						<Columns3Icon data-icon="inline-start" />
						{m.exp_columns_and_sort()}
					</Button>
					{#if data.preview.table}
						<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- custom() usa resolve() -->
						<Button size="sm" variant="outline" href={custom(data.preview.table.q)}>
							<SlidersHorizontalIcon data-icon="inline-start" />
							{m.qx_open()}
						</Button>
					{/if}
					{#if data.exports}
						<Button size="sm" variant="outline" disabled={!data.preview.table} onclick={startSave}>
							<SaveIcon data-icon="inline-start" />
							{opened ? m.exp_update() : m.exp_save()}
						</Button>
					{/if}
				{/snippet}
				<FilterBar {fields} search="q" />
				{#if data.preview.table && columnsOpen}
					<PageSection title={m.exp_columns_and_sort()}>
						{#snippet description()}{m.exp_columns_hint()}{/snippet}
						<Columns
							all={data.preview.table.all_headers}
							columns={data.params.columns ?? ''}
							sort={data.params.sort ?? ''}
							onchange={change}
						/>
					</PageSection>
				{/if}
				{#if data.missing.length}
					<EmptyState
						icon={SlidersHorizontalIcon}
						title={m.exp_required_title()}
						description={m.exp_required_hint({ filters: missing })}
						compact
					/>
				{/if}
				{#if data.preview.error}<ErrorAlert message={data.preview.error} />{/if}
				{#if data.preview.table}
					{@const t = data.preview.table}
					{#if t.rows.length === 0}
						<EmptyState title={m.exp_empty()} compact />
					{:else}
						<div class="overflow-x-auto rounded-xl border bg-card">
							<Table.Root>
								<Table.Header>
									<Table.Row>
										{#each t.headers as h (h)}<Table.Head>{h}</Table.Head>{/each}
									</Table.Row>
								</Table.Header>
								<Table.Body>
									{#each t.rows as row, i (i)}
										<Table.Row>
											{#each row as cell, j (j)}
												<Table.Cell
													class={cn(/^-?[\d.]+,\d{2}$/.test(cell) && 'text-right tabular-nums')}
													>{cell}</Table.Cell
												>
											{/each}
										</Table.Row>
									{/each}
								</Table.Body>
							</Table.Root>
						</div>
						<Pagination total={t.total} perPage={t.per_page} />
					{/if}
				{/if}
			</PageSection>
		{/if}
	</div>
</div>

<FormDialog
	bind:open={saving}
	title={opened ? m.exp_update() : m.exp_save()}
	description={m.exp_save_hint()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="ex-name">{m.exp_name()}</Field.FieldLabel>
			<Input id="ex-name" required maxlength={120} bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ex-format">{m.exp_format()}</Field.FieldLabel>
			<Choice
				id="ex-format"
				items={[
					{ value: 'xlsx', label: 'Excel' },
					{ value: 'csv', label: 'CSV' }
				]}
				bind:value={form.format}
			/>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="ex-day">{m.exp_day()}</Field.FieldLabel>
				<Input id="ex-day" type="number" min="1" max="28" bind:value={form.day} />
			</Field.Field>
			<Field.Field class="sm:col-span-2">
				<Field.FieldLabel for="ex-to">{m.exp_recipients()}</Field.FieldLabel>
				<Input id="ex-to" bind:value={form.recipients} required={!!form.day} />
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.exp_schedule_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>
