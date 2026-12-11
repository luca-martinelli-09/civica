<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { slug } from '#lib/slug.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { inheritedPaper, kindLabel, paperLabel } from './labels.js';
	import type { PageProps } from './$types';

	/**
	 * Template e modelli. Un template è la pagina intera (la carta intestata) con `{{ content }}`;
	 * un modello è il documento, che può stare dentro un template. Il formato si eredita.
	 */
	let { data }: PageProps = $props();

	const isLayout = (kind: string) => kind === 'layout' || kind === 'email_layout';
	const layouts = $derived(data.templates.filter((t) => isLayout(t.kind)));
	const models = $derived(data.templates.filter((t) => !isLayout(t.kind) && t.kind !== 'email'));
	const nameOf = (code: string | null | undefined) =>
		data.templates.find((t) => t.code === code)?.name ?? code ?? '';
	const paperOf = (t: Schemas['TemplateSummary']) => {
		if (t.kind.startsWith('email')) return '—';
		const own = t.paper ?? inheritedPaper(data.templates, t.parent_code);
		const label = own ? (paperLabel[own]?.() ?? own) : '';
		return t.paper ? label : m.tpl_paper_inherited({ paper: label });
	};
	const open = (code: string) => goto(resolve('/(app)/impostazioni/modelli/[code]', { code }));

	// un modello nasce come copia di una lettera o di un attestato, e si cambia da lì
	const bases = $derived(models.filter((t) => t.issuable));
	let creating = $state(false);
	let form = $state({ name: '', base: '' });
	function start() {
		form = { name: '', base: bases[0]?.code ?? '' };
		creating = true;
	}
	async function create() {
		const base = await api<Schemas['TemplateDetail']>(
			`/document-templates/${encodeURIComponent(form.base)}`
		);
		const code = slug(form.name);
		await api('/document-templates', {
			method: 'POST',
			body: {
				code,
				kind: base.template.kind,
				name: form.name,
				paper: base.template.paper,
				parent_code: base.template.parent_code,
				html: base.template.html,
				guardian_signature_rule: base.template.guardian_signature_rule,
				fields: base.template.fields
			} satisfies Schemas['NewTemplate']
		});
		await open(code);
	}

	// il modello di una notifica parte dal testo di sistema
	async function customize(code: string) {
		await api(`/email-notices/${encodeURIComponent(code)}/customize`, { method: 'POST' });
		await open(code);
	}

	// un template nuovo estende di solito la carta intestata e aggiunge qualcosa attorno
	let creatingLayout = $state(false);
	let layoutForm = $state({ name: '', family: 'layout', parent: '', paper: 'a4' });
	const parents = $derived(layouts.filter((t) => t.kind === layoutForm.family));
	function startLayout() {
		layoutForm = { name: '', family: 'layout', parent: 'carta-intestata', paper: 'a4' };
		creatingLayout = true;
	}
	// le email partono dal template email di base, i documenti dalla carta intestata
	$effect(() => {
		if (!parents.some((t) => t.code === layoutForm.parent))
			layoutForm.parent = parents[0]?.code ?? '';
	});
	async function createLayout() {
		const code = slug(layoutForm.name);
		const parent = layoutForm.parent || null;
		await api('/document-templates', {
			method: 'POST',
			body: {
				code,
				kind: layoutForm.family,
				name: layoutForm.name,
				paper: parent || layoutForm.family === 'email_layout' ? null : layoutForm.paper,
				parent_code: parent,
				html: parent
					? '<div>\n  {{ content }}\n</div>\n<footer style="margin-top: 24pt; font-size: 8pt;">{{ org.name }}</footer>\n'
					: '<style>\n  body { font-family: "DejaVu Sans", sans-serif; font-size: 10pt; }\n</style>\n{{ content }}\n'
			} satisfies Schemas['NewTemplate']
		});
		await open(code);
	}

	type T = Schemas['TemplateSummary'];
	type E = Schemas['EmailNotice'];
	const editHref = (code: string) => resolve('/(app)/impostazioni/modelli/[code]', { code });
	const kindColumn: Column<T> = { label: m.docs_type(), cell: kindCell };
	const columns: Column<T>[] = [
		{ label: m.tpl_name(), cell: nameCell, primary: true },
		{ label: m.tpl_parent(), cell: parentCell, from: 'lg' },
		{ label: m.tpl_paper(), cell: paperCell, from: 'lg' },
		{ label: m.tpl_versions(), cell: versionCell, end: true }
	];
	const modelColumns = [columns[0], kindColumn, ...columns.slice(1)];
	const emailColumns: Column<E>[] = [
		{ label: m.tpl_name(), cell: emailNameCell, primary: true },
		{ label: m.tpl_versions(), cell: emailVersionCell, end: true }
	];
</script>

<svelte:head><title>{m.tpl_title()} · {m.app_name()}</title></svelte:head>

{#snippet nameCell(t: T)}
	<span class="flex flex-col">
		<span class="font-medium">{t.name}</span>
		{#if t.description}<span class="text-xs text-muted-foreground">{t.description}</span>{/if}
	</span>
{/snippet}
{#snippet kindCell(t: T)}{kindLabel[t.kind]?.() ?? t.kind}{/snippet}
{#snippet parentCell(t: T)}{t.parent_code ? nameOf(t.parent_code) : m.tpl_parent_none()}{/snippet}
{#snippet paperCell(t: T)}{paperOf(t)}{/snippet}
{#snippet versionCell(t: T)}
	<Badge variant="secondary">{m.tpl_version({ version: t.version })}</Badge>
{/snippet}
{#snippet menu(t: T)}
	<RowMenu name={t.name} actions={[{ label: m.tpl_edit(), href: editHref(t.code) }]} />
{/snippet}
{#snippet emailNameCell(n: E)}
	<span class="flex flex-col">
		<span class="font-medium">{n.name}</span>
		<span class="text-xs text-muted-foreground">{n.description}</span>
	</span>
{/snippet}
{#snippet emailVersionCell(n: E)}
	{#if n.version}
		<Badge variant="secondary">{m.tpl_version({ version: n.version })}</Badge>
	{:else}
		<span class="text-xs text-muted-foreground">{m.tpl_email_system()}</span>
	{/if}
{/snippet}
{#snippet emailMenu(n: E)}
	<RowMenu
		name={n.name}
		actions={[
			n.version
				? { label: m.tpl_edit(), href: editHref(n.code) }
				: { label: m.tpl_email_customize(), onselect: () => customize(n.code) }
		]}
	/>
{/snippet}

<div class="flex flex-col gap-6">
	<PageHeader title={m.tpl_title()} description={m.tpl_description()} />

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.tpl_layouts_title()}</h2></Card.Title>
			<Card.Description>{m.tpl_layouts_description({ token: '{{ content }}' })}</Card.Description>
			<Card.Action>
				<Button size="sm" variant="outline" onclick={startLayout}>
					<PlusIcon data-icon="inline-start" />
					{m.tpl_new_layout()}
				</Button>
			</Card.Action>
		</Card.Header>
		<Card.Content
			><DataTable
				rows={layouts}
				key={(t) => t.code}
				name={(t) => t.name}
				label={m.tpl_layouts_title()}
				columns={modelColumns}
				{menu}
			/></Card.Content
		>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.tpl_models_title()}</h2></Card.Title>
			<Card.Description>{m.tpl_models_description()}</Card.Description>
			<Card.Action>
				<Button size="sm" variant="outline" onclick={start}>
					<PlusIcon data-icon="inline-start" />
					{m.tpl_new()}
				</Button>
			</Card.Action>
		</Card.Header>
		<Card.Content
			><DataTable
				rows={models}
				key={(t) => t.code}
				name={(t) => t.name}
				label={m.tpl_models_title()}
				columns={modelColumns}
				{menu}
			/></Card.Content
		>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.tpl_emails_title()}</h2></Card.Title>
			<Card.Description>{m.tpl_emails_description()}</Card.Description>
		</Card.Header>
		<Card.Content>
			<DataTable
				rows={data.notices}
				key={(n) => n.code}
				name={(n) => n.name}
				label={m.tpl_emails_title()}
				columns={emailColumns}
				menu={emailMenu}
			/>
		</Card.Content>
	</Card.Root>
</div>

<FormDialog
	bind:open={creating}
	title={m.tpl_new()}
	description={m.tpl_new_hint()}
	onsubmit={create}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="new-name">{m.tpl_name()}</Field.FieldLabel>
			<Input id="new-name" required maxlength={120} bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="new-base">{m.tpl_new_base()}</Field.FieldLabel>
			<Choice
				id="new-base"
				items={bases.map((t) => ({ value: t.code, label: t.name }))}
				bind:value={form.base}
			/>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={creatingLayout}
	title={m.tpl_new_layout()}
	description={m.tpl_new_layout_hint({ token: '{{ content }}' })}
	onsubmit={createLayout}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="layout-name">{m.tpl_name()}</Field.FieldLabel>
			<Input id="layout-name" required maxlength={120} bind:value={layoutForm.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="layout-family">{m.tpl_layout_for()}</Field.FieldLabel>
			<Choice
				id="layout-family"
				items={[
					{ value: 'layout', label: m.tpl_kind_layout() },
					{ value: 'email_layout', label: m.tpl_kind_email_layout() }
				]}
				bind:value={layoutForm.family}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="layout-parent">{m.tpl_parent()}</Field.FieldLabel>
			<Choice
				id="layout-parent"
				items={[
					{ value: '', label: m.tpl_parent_none() },
					...parents.map((t) => ({ value: t.code, label: t.name }))
				]}
				bind:value={layoutForm.parent}
			/>
		</Field.Field>
		{#if !layoutForm.parent && layoutForm.family === 'layout'}
			<Field.Field>
				<Field.FieldLabel for="layout-paper">{m.tpl_paper()}</Field.FieldLabel>
				<Choice
					id="layout-paper"
					items={Object.entries(paperLabel).map(([value, label]) => ({ value, label: label() }))}
					bind:value={layoutForm.paper}
				/>
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>
