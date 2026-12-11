<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import ArrowDownIcon from '@lucide/svelte/icons/arrow-down';
	import ArrowUpIcon from '@lucide/svelte/icons/arrow-up';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import PlayIcon from '@lucide/svelte/icons/play';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SaveIcon from '@lucide/svelte/icons/save';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import Conditions from './conditions.svelte';
	import {
		emptyForm,
		fields,
		alias,
		fromQuery,
		manyNavs,
		toText,
		type Agg,
		type Form
	} from './query.js';
	import type { PageProps } from './$types';

	/** Esportazione personalizzata: il costruttore e la stessa richiesta in OData, l'anteprima a
	 * tutta larghezza, il file e il salvataggio come modello. */
	let { data }: PageProps = $props();

	const roots = $derived(data.catalog.filter((e) => e.root));
	const firstRoot = () => data.catalog.find((e) => e.root)?.name ?? '';
	function formOf(q: string, parsed: unknown): Form | null {
		if (parsed) return fromQuery(parsed as Parameters<typeof fromQuery>[0]);
		return data.catalog.some((e) => e.root && e.name === q) ? emptyForm(q) : null;
	}

	// svelte-ignore state_referenced_locally
	const first = formOf(data.q, data.preview.table?.query);
	let form = $state<Form>(first ?? emptyForm(firstRoot()));
	let textOnly = $state(!first);
	let mode = $state<'builder' | 'text'>(first ? 'builder' : 'text');
	// svelte-ignore state_referenced_locally
	let text = $state(data.q);

	function go(q: string) {
		const params = new URLSearchParams(data.template ? { q, modello: data.template.id } : { q });
		const url = `${resolve('/(app)/esportazioni/personalizzata')}?${params}`;
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		return goto(url, {
			replace: true,
			reset: false
		});
	}

	// una richiesta arrivata da fuori dal costruttore (testo, modello salvato): si rilegge
	$effect(() => {
		const q = data.q;
		const parsed = data.preview.table?.query;
		untrack(() => {
			text = q;
			if (q === toText(form, data.catalog)) return;
			const next = formOf(q, parsed);
			if (next) form = next;
			textOnly = !next && !!parsed;
		});
	});

	// il costruttore aggiorna l'anteprima dopo una pausa
	$effect(() => {
		const q = toText(form, data.catalog);
		if (mode !== 'builder' || textOnly) return;
		const timer = setTimeout(() => q !== data.q && go(q), 500);
		return () => clearTimeout(timer);
	});

	const own = $derived(fields(data.catalog, form.entity));
	const navs = $derived(manyNavs(data.catalog, form.entity));
	const navTarget = (nav: string) => navs.find((n) => n.name === nav)?.target ?? '';
	const funcs: { value: Agg; label: () => string }[] = [
		{ value: 'count', label: m.qx_func_count },
		{ value: 'sum', label: m.qx_func_sum },
		{ value: 'min', label: m.qx_func_min },
		{ value: 'max', label: m.qx_func_max },
		{ value: 'average', label: m.qx_func_average }
	];
	const label = (path: string) => own.find((f) => f.value === path)?.label ?? path;
	const sortKeys = $derived([
		...own.map((f) => ({ value: f.value, label: f.label })),
		...form.compute
			.filter((c) => alias(c.alias))
			.map((c) => ({ value: alias(c.alias), label: c.alias }))
	]);

	function move(i: number, by: number) {
		const s = [...form.select];
		[s[i], s[i + by]] = [s[i + by], s[i]];
		form.select = s;
	}

	const fileUrl = (format: string) =>
		`/api/queries/file?${new URLSearchParams({ q: data.q, format })}`;

	let saving = $state(false);
	let save = $state({ name: '', format: 'xlsx', day: null as number | null, recipients: '' });
	function startSave() {
		const t = data.template;
		save = {
			name: t?.name ?? '',
			format: t?.format ?? 'xlsx',
			day: t?.schedule_day ?? null,
			recipients: t?.recipients.join(', ') ?? ''
		};
		saving = true;
	}
	async function submitSave() {
		const body = {
			name: save.name,
			dataset: 'query',
			columns: [],
			filters: { q: data.q } as unknown as Record<string, never>,
			format: save.format,
			schedule_day: save.day || null,
			recipients: save.recipients
				.split(/[,;\s]+/)
				.map((r) => r.trim())
				.filter(Boolean)
		} satisfies Schemas['ExportTemplateInput'];
		if (data.template) {
			await api(`/export-templates/${data.template.id}`, { method: 'PUT', body });
		} else {
			const created = await api<Schemas['Saved']>('/export-templates', { method: 'POST', body });
			const url = `${resolve('/(app)/esportazioni/personalizzata')}?modello=${created.id}`;
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
			await goto(url, { replace: true });
		}
	}
</script>

<svelte:head><title>{m.qx_title()} · {m.app_name()}</title></svelte:head>

<div class="flex flex-col gap-6">
	<PageHeader
		title={data.template ? data.template.name : m.qx_title()}
		description={m.qx_description()}
		crumbs={[{ label: m.exp_title(), href: resolve('/(app)/esportazioni') }]}
	>
		{#if data.exports}
			<Button variant="outline" onclick={startSave} disabled={!data.preview.table}>
				<SaveIcon data-icon="inline-start" />
				{data.template ? m.exp_update() : m.exp_save()}
			</Button>
		{/if}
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
	</PageHeader>

	<div
		class="flex flex-wrap items-center gap-1 border-b pb-2"
		role="group"
		aria-label={m.qx_mode()}
	>
		{#each [['builder', m.qx_builder()], ['text', m.qx_text()]] as [value, name] (value)}
			<Button
				size="sm"
				variant={mode === value ? 'secondary' : 'ghost'}
				aria-pressed={mode === value}
				onclick={() => (mode = value as 'builder' | 'text')}
			>
				{name}
			</Button>
		{/each}
	</div>

	{#if mode === 'text'}
		<form
			class="flex flex-col gap-4 rounded-xl bg-card p-5 ring-1 ring-foreground/10 md:p-6"
			onsubmit={(e) => {
				e.preventDefault();
				go(text.trim());
			}}
		>
			<Field.Field>
				<Field.FieldLabel for="qx-text">{m.qx_text()}</Field.FieldLabel>
				<Textarea
					id="qx-text"
					rows={5}
					class="font-mono text-sm"
					spellcheck={false}
					bind:value={text}
				/>
				<Field.FieldDescription>
					{m.qx_text_hint({ sets: roots.map((r) => r.name).join(', ') })}
				</Field.FieldDescription>
			</Field.Field>
			<Button type="submit" class="w-fit" disabled={!text.trim()}>
				<PlayIcon data-icon="inline-start" />
				{m.qx_apply()}
			</Button>
		</form>
	{:else if textOnly}
		<p class="text-sm text-muted-foreground">{m.qx_text_only()}</p>
	{:else}
		<div class="grid gap-6 2xl:grid-cols-2">
			<PageSection title={m.qx_columns()}>
				{#snippet description()}{m.qx_columns_hint()}{/snippet}
				<Field.Field class="max-w-sm">
					<Field.FieldLabel for="qx-entity">{m.qx_entity()}</Field.FieldLabel>
					<Choice
						id="qx-entity"
						items={roots.map((r) => ({ value: r.name, label: r.label }))}
						value={form.entity}
						onchange={(v) => (form = emptyForm(v))}
					/>
				</Field.Field>
				{#if form.select.length}
					<ol class="flex flex-col gap-1">
						{#each form.select as path, i (path)}
							<li class="flex items-center gap-2 text-sm">
								<span class="min-w-0 flex-1">{label(path)}</span>
								<Button
									variant="ghost"
									size="icon"
									aria-label={m.exp_move_up({ name: label(path) })}
									disabled={i === 0}
									onclick={() => move(i, -1)}><ArrowUpIcon /></Button
								>
								<Button
									variant="ghost"
									size="icon"
									aria-label={m.exp_move_down({ name: label(path) })}
									disabled={i === form.select.length - 1}
									onclick={() => move(i, 1)}><ArrowDownIcon /></Button
								>
								<Button
									variant="ghost"
									size="icon"
									aria-label={m.qx_remove()}
									onclick={() => (form.select = form.select.filter((p) => p !== path))}
									><XIcon /></Button
								>
							</li>
						{/each}
					</ol>
				{/if}
				<SearchChoice
					id="qx-add-column"
					class="max-w-md"
					placeholder={m.qx_add_column()}
					aria-label={m.qx_add_column()}
					items={own
						.filter((f) => !form.select.includes(f.value))
						.map((f) => ({ value: f.value, label: f.label }))}
					value=""
					onchange={(v) => v && (form.select = [...form.select, v])}
				/>
			</PageSection>

			<PageSection title={m.qx_filters()}>
				{#snippet description()}{m.qx_filters_hint()}{/snippet}
				{#snippet action()}
					<Button
						variant="outline"
						size="sm"
						onclick={() => (form.where = [...form.where, { path: '', op: 'eq', value: '' }])}
					>
						<PlusIcon data-icon="inline-start" />
						{m.qx_add_condition()}
					</Button>
				{/snippet}
				{#if form.where.length}
					<Conditions id="qx-where" fields={own} bind:list={form.where} add={false} />
				{/if}
			</PageSection>

			<PageSection title={m.qx_links()}>
				{#snippet description()}{m.qx_links_hint()}{/snippet}
				{#snippet action()}
					<Button
						variant="outline"
						size="sm"
						disabled={navs.length === 0}
						onclick={() =>
							(form.links = [...form.links, { nav: navs[0].name, none: false, where: [] }])}
					>
						<PlusIcon data-icon="inline-start" />
						{m.qx_add_link()}
					</Button>
				{/snippet}
				{#each form.links as link, i (i)}
					<div class="flex flex-col gap-2 rounded-md border p-3">
						<div class="flex flex-wrap items-center gap-2">
							<Choice
								class="w-40"
								aria-label={m.qx_has()}
								items={[
									{ value: 'some', label: m.qx_has() },
									{ value: 'none', label: m.qx_has_none() }
								]}
								value={link.none ? 'none' : 'some'}
								onchange={(v) => (form.links[i].none = v === 'none')}
							/>
							<Choice
								class="w-56"
								aria-label={m.qx_link()}
								items={navs.map((n) => ({ value: n.name, label: n.label }))}
								value={link.nav}
								onchange={(v) => (form.links[i] = { ...link, nav: v, where: [] })}
							/>
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.qx_remove()}
								onclick={() => (form.links = form.links.filter((_, j) => j !== i))}
								><XIcon /></Button
							>
						</div>
						<Conditions
							id="qx-link-{i}"
							fields={fields(data.catalog, navTarget(link.nav))}
							bind:list={form.links[i].where}
						/>
					</div>
				{/each}
			</PageSection>

			<PageSection title={m.qx_compute()}>
				{#snippet description()}{m.qx_compute_hint()}{/snippet}
				{#snippet action()}
					<Button
						variant="outline"
						size="sm"
						disabled={navs.length === 0}
						onclick={() =>
							(form.compute = [
								...form.compute,
								{ nav: navs[0].name, func: 'count', field: '', where: [], alias: navs[0].label }
							])}
					>
						<PlusIcon data-icon="inline-start" />
						{m.qx_add_compute()}
					</Button>
				{/snippet}
				{#each form.compute as c, i (i)}
					{@const target = fields(data.catalog, navTarget(c.nav))}
					<div class="flex flex-col gap-2 rounded-md border p-3">
						<div class="grid gap-2 sm:grid-cols-[repeat(3,minmax(0,1fr))_minmax(0,1.2fr)_auto]">
							<Choice
								aria-label={m.qx_function()}
								items={funcs.map((f) => ({ value: f.value, label: f.label() }))}
								value={c.func}
								onchange={(v) => (form.compute[i].func = v as Agg)}
							/>
							<Choice
								aria-label={m.qx_link()}
								items={navs.map((n) => ({ value: n.name, label: n.label }))}
								value={c.nav}
								onchange={(v) => (form.compute[i] = { ...c, nav: v, field: '', where: [] })}
							/>
							{#if c.func === 'count'}
								<span></span>
							{:else}
								<SearchChoice
									aria-label={m.qx_field()}
									clearable={false}
									items={target
										.filter((f) =>
											c.func === 'sum' || c.func === 'average'
												? f.kind === 'number' || f.kind === 'money'
												: f.kind !== 'bool'
										)
										.map((f) => ({ value: f.value, label: f.label }))}
									value={c.field}
									onchange={(v) => (form.compute[i].field = v)}
								/>
							{/if}
							<Input
								aria-label={m.qx_column_name()}
								placeholder={m.qx_column_name()}
								bind:value={form.compute[i].alias}
							/>
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.qx_remove()}
								onclick={() => (form.compute = form.compute.filter((_, j) => j !== i))}
								><XIcon /></Button
							>
						</div>
						<Conditions id="qx-compute-{i}" fields={target} bind:list={form.compute[i].where} />
					</div>
				{/each}
			</PageSection>

			<PageSection title={m.qx_order()} class="2xl:col-span-2">
				{#snippet action()}
					<Button
						variant="outline"
						size="sm"
						disabled={sortKeys.length === 0}
						onclick={() =>
							(form.orderby = [...form.orderby, { key: sortKeys[0].value, desc: false }])}
					>
						<PlusIcon data-icon="inline-start" />
						{m.qx_add_order()}
					</Button>
				{/snippet}
				{#each form.orderby as o, i (i)}
					<div class="flex flex-wrap items-center gap-2">
						<SearchChoice
							class="w-72"
							aria-label={m.exp_sort()}
							clearable={false}
							items={sortKeys}
							value={o.key}
							onchange={(v) => (form.orderby[i].key = v)}
						/>
						<Choice
							class="w-40"
							aria-label={m.exp_direction()}
							items={[
								{ value: 'asc', label: m.exp_ascending() },
								{ value: 'desc', label: m.exp_descending() }
							]}
							value={o.desc ? 'desc' : 'asc'}
							onchange={(v) => (form.orderby[i].desc = v === 'desc')}
						/>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.qx_remove()}
							onclick={() => (form.orderby = form.orderby.filter((_, j) => j !== i))}
							><XIcon /></Button
						>
					</div>
				{/each}
				<Field.Field class="w-40">
					<Field.FieldLabel for="qx-top">{m.qx_top()}</Field.FieldLabel>
					<Input id="qx-top" inputmode="numeric" bind:value={form.top} />
				</Field.Field>
			</PageSection>
		</div>
	{/if}

	<PageSection bare title={m.qx_preview()} count={data.preview.table?.total}>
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
								{#each t.headers as h, i (i)}<Table.Head>{h}</Table.Head>{/each}
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each t.rows as row, i (i)}
								<Table.Row>
									{#each row as cell, j (j)}
										<Table.Cell
											class={cn(/^-?[\d.]+(,\d+)?$/.test(cell) && 'text-right tabular-nums')}
											>{cell}</Table.Cell
										>
									{/each}
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				</div>
				{#if t.total > t.rows.length}
					<p class="text-xs text-muted-foreground">
						{m.exp_preview_more({ shown: t.rows.length, total: t.total })}
					</p>
				{/if}
			{/if}
		{/if}
	</PageSection>
</div>

<FormDialog
	bind:open={saving}
	title={data.template ? m.exp_update() : m.exp_save()}
	description={m.exp_save_hint()}
	onsubmit={submitSave}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="qx-name">{m.exp_name()}</Field.FieldLabel>
			<Input id="qx-name" required maxlength={120} bind:value={save.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="qx-format">{m.exp_format()}</Field.FieldLabel>
			<Choice
				id="qx-format"
				items={[
					{ value: 'xlsx', label: 'Excel' },
					{ value: 'csv', label: 'CSV' }
				]}
				bind:value={save.format}
			/>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="qx-day">{m.exp_day()}</Field.FieldLabel>
				<Input id="qx-day" type="number" min="1" max="28" bind:value={save.day} />
			</Field.Field>
			<Field.Field class="sm:col-span-2">
				<Field.FieldLabel for="qx-to">{m.exp_recipients()}</Field.FieldLabel>
				<Input id="qx-to" bind:value={save.recipients} required={!!save.day} />
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.exp_schedule_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>
