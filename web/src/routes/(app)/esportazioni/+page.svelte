<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import ArchiveIcon from '@lucide/svelte/icons/archive';
	import Columns3Icon from '@lucide/svelte/icons/columns-3';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import SaveIcon from '@lucide/svelte/icons/save';
	import SlidersHorizontalIcon from '@lucide/svelte/icons/sliders-horizontal';
	import { api, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import Columns from './columns.svelte';
	import Filters from './filters.svelte';
	import { LIST_KEYS, type ListKey } from './keys.js';
	import Templates from './templates.svelte';
	import type { PageProps } from './$types';

	/** Tutte le esportazioni: elenchi pronti con filtri, colonne e ordine, salvabili come modelli. */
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
		relationships: m.exp_list_relationships,
		bookings: m.exp_list_bookings,
		query: m.qx_list
	};
	const listName = (code: string) =>
		names[code]?.() ?? data.lists.find((l) => l.code === code)?.label ?? code;

	type Params = Partial<Record<ListKey, string>>;
	function go(code: string, params: Params, template = '') {
		const q = new URLSearchParams(
			Object.entries({ elenco: code, modello: template, ...params }).filter(([, v]) => v)
		);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		return goto(`${resolve('/(app)/esportazioni')}?${q}`, { replace: true });
	}
	const change = (c: Params) =>
		data.list && go(data.list.code, { ...data.params, ...c }, data.template);

	const fileUrl = (format: string) =>
		`/api/lists/${data.list?.code}/file?${new URLSearchParams({ ...data.params, format })}`;

	let columnsOpen = $state(false);

	// salvataggio come esportazione personalizzata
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
		const { columns, ...filters } = data.params;
		const body = {
			name: form.name,
			dataset: data.list.code,
			columns: columns ? columns.split('|') : (data.preview.table?.all_headers ?? []),
			// lo schema descrive i filtri come oggetto libero
			filters: filters as Record<string, never>,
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
			await go(data.list.code, data.params, created.id);
		}
	}

	function open(t: Schemas['ExportTemplate']) {
		if (t.dataset === 'query') {
			const url = `${resolve('/(app)/esportazioni/personalizzata')}?modello=${t.id}`;
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
			return goto(url);
		}
		const params: Params = {};
		for (const k of LIST_KEYS) {
			const v = (t.filters as Record<string, unknown>)[k];
			if (v != null && v !== '') params[k] = String(v);
		}
		if (t.columns.length) params.columns = t.columns.join('|');
		go(t.dataset, params, t.id);
	}
</script>

<svelte:head><title>{m.exp_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.exp_title()} description={m.exp_description()}>
	<Button href={resolve('/(app)/esportazioni/personalizzata')}>
		<SlidersHorizontalIcon data-icon="inline-start" />
		{m.qx_title()}
	</Button>
</PageHeader>

<div class="grid items-start gap-4 lg:grid-cols-[15rem_minmax(0,1fr)]">
	<Field.Field class="lg:hidden">
		<Field.FieldLabel for="exp-list">{m.exp_lists()}</Field.FieldLabel>
		<Choice
			id="exp-list"
			items={data.lists.map((l) => ({ value: l.code, label: listName(l.code) }))}
			value={data.list?.code ?? ''}
			onchange={(v) => go(v, {})}
		/>
	</Field.Field>
	<nav aria-label={m.exp_lists()} class="hidden flex-col gap-1 lg:flex">
		<h2 class="px-2 text-sm font-medium text-muted-foreground">{m.exp_lists()}</h2>
		{#each data.lists as l (l.code)}
			<Button
				variant={l.code === data.list?.code ? 'secondary' : 'ghost'}
				class="justify-start"
				aria-current={l.code === data.list?.code ? 'page' : undefined}
				onclick={() => go(l.code, {})}
			>
				{listName(l.code)}
			</Button>
		{/each}
	</nav>

	<div class="flex min-w-0 flex-col gap-4">
		{#if !data.list}
			<Empty.Root>
				<Empty.Header>
					<Empty.Title>{m.exp_no_lists()}</Empty.Title>
				</Empty.Header>
			</Empty.Root>
		{:else}
			<Card.Root>
				<Card.Header>
					<Card.Title>
						<h2>
							{opened ? `${opened.name} · ${listName(data.list.code)}` : listName(data.list.code)}
						</h2>
					</Card.Title>
					<Card.Description>
						{data.preview.table
							? m.exp_rows({ count: data.preview.table.total })
							: m.exp_pick_filters()}
					</Card.Description>
					<Card.Action class="flex flex-wrap gap-2">
						<Button
							size="sm"
							variant={columnsOpen ? 'secondary' : 'ghost'}
							aria-expanded={columnsOpen}
							disabled={!data.preview.table}
							onclick={() => (columnsOpen = !columnsOpen)}
						>
							<Columns3Icon data-icon="inline-start" />
							{m.exp_columns_and_sort()}
						</Button>
						{#if data.exports}
							<Button size="sm" variant="ghost" onclick={startSave}>
								<SaveIcon data-icon="inline-start" />
								{opened ? m.exp_update() : m.exp_save()}
							</Button>
						{/if}
					</Card.Action>
				</Card.Header>
				<Card.Content class="flex flex-col gap-4">
					<Filters
						list={data.list}
						params={data.params}
						structure={data.structure}
						options={data.options}
						onchange={change}
					/>
					{#if data.preview.error}<ErrorAlert message={data.preview.error} />{/if}
					<div class="flex flex-wrap gap-2">
						{#each [['xlsx', 'Excel'], ['csv', 'CSV'], ['pdf', 'PDF']] as [format, label] (format)}
							<Button
								variant={format === 'xlsx' ? 'default' : 'outline'}
								href={data.preview.table ? fileUrl(format) : undefined}
								disabled={!data.preview.table}
								download
							>
								<FileDownIcon data-icon="inline-start" />
								{label}
							</Button>
						{/each}
					</div>
				</Card.Content>
			</Card.Root>

			{#if data.preview.table && columnsOpen}
				<Card.Root>
					<Card.Header>
						<Card.Title><h2>{m.exp_columns_and_sort()}</h2></Card.Title>
						<Card.Description>{m.exp_columns_hint()}</Card.Description>
					</Card.Header>
					<Card.Content>
						<Columns
							all={data.preview.table.all_headers}
							columns={data.params.columns ?? ''}
							sort={data.params.sort ?? ''}
							onchange={change}
						/>
					</Card.Content>
				</Card.Root>
			{/if}

			{#if data.preview.table}
				{@const t = data.preview.table}
				<Card.Root class="py-0">
					{#if t.rows.length === 0}
						<p class="p-4 text-sm text-muted-foreground">{m.exp_empty()}</p>
					{:else}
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
						{#if t.total > t.rows.length}
							<p class="px-4 pb-3 text-xs text-muted-foreground">
								{m.exp_preview_more({ shown: t.rows.length, total: t.total })}
							</p>
						{/if}
					{/if}
				</Card.Root>
			{/if}
		{/if}

		{#if data.exports}
			<Templates exports={data.exports} {listName} current={data.template} onopen={open} />

			<Card.Root>
				<Card.Header>
					<Card.Title><h2>{m.exp_backup()}</h2></Card.Title>
					<Card.Description>{m.exp_backup_hint()}</Card.Description>
				</Card.Header>
				<Card.Content>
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
				</Card.Content>
			</Card.Root>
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
