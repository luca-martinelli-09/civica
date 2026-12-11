<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, apiRaw, ApiError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DocumentPreview from '#lib/components/templates/document-preview.svelte';
	import FieldValues from '#lib/components/templates/field-values.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	let { personId, issued }: { personId: string; issued: Schemas['IssuedDocument'][] } = $props();

	let open = $state(false);
	let templates = $state<Schemas['TemplateSummary'][]>([]);
	let code = $state('');
	let values = $state<Record<string, string>>({});
	const chosen = $derived(templates.find((t) => t.code === code));
	// a ogni modello scelto i campi ripartono vuoti
	$effect(() => {
		void code;
		values = {};
	});
	let error = $state<string | null>(null);

	async function add() {
		error = null;
		try {
			templates = (await api<Schemas['TemplateSummary'][]>('/document-templates')).filter(
				(t) => t.issuable
			);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			return;
		}
		code = templates[0]?.code ?? '';
		open = true;
	}

	// firma di un tutore: con la regola "uno con dichiarazione" e più tutori la si chiede subito
	let signing = $state<{ doc: Schemas['IssuedDocument']; guardian: Schemas['GuardianRef'] } | null>(
		null
	);
	let signOpen = $state(false);
	let declaration = $state(false);
	const needsDeclaration = $derived(
		signing?.doc.signatures.rule === 'one_with_declaration' &&
			signing.doc.signatures.missing.length + signing.doc.signatures.signed.length > 1
	);
	const sign = () =>
		api(`/issued-documents/${signing!.doc.id}/signatures`, {
			method: 'POST',
			body: {
				guardian_id: signing!.guardian.id,
				declaration: needsDeclaration && declaration
			} satisfies Schemas['SignatureInput']
		});

	const request = (): Schemas['IssueRequest'] => ({
		code,
		values: Object.fromEntries(
			Object.entries(values)
				.map(([k, v]) => [k, String(v ?? '').trim()])
				.filter(([, v]) => v)
		)
	});
	const issue = () =>
		api(`/persons/${personId}/issued-documents`, { method: 'POST', body: request() });

	// anteprima con i dati della persona e i valori scritti, aggiornata mentre si scrive
	let preview = $state('');
	let previewError = $state<string | null>(null);
	$effect(() => {
		if (!open || !code) return;
		const body = request();
		const timer = setTimeout(async () => {
			try {
				const res = await apiRaw(`/persons/${personId}/issued-documents/preview`, {
					method: 'POST',
					body
				});
				preview = await res.text();
				previewError = null;
			} catch (e) {
				previewError = e instanceof ApiError ? e.message : m.error_internal();
			}
		}, 350);
		return () => clearTimeout(timer);
	});

	type D = Schemas['IssuedDocument'];
	const columns: Column<D>[] = [
		{ label: m.issued_template(), cell: docCell, primary: true },
		{ label: m.issued_signatures(), cell: signCell, has: (d) => !!d.signatures.rule }
	];
</script>

{#snippet docCell(d: D)}
	<span class="flex flex-col gap-1">
		<span class="font-medium">{d.template_name}</span>
		<span class="text-xs text-muted-foreground">
			{m.issued_meta({
				version: d.template_version,
				date: date(d.issued_at),
				code: d.verification_code
			})}
		</span>
	</span>
{/snippet}
{#snippet signCell(d: D)}
	{#if d.signatures.rule}
		<span class="flex flex-wrap items-center gap-2 text-xs">
			<Badge variant={d.signatures.complete ? 'secondary' : 'outline'}>
				{d.signatures.complete ? m.issued_signed() : m.issued_unsigned()}
			</Badge>
			{#each d.signatures.signed as s (s.guardian_id)}
				<span class="text-muted-foreground">✓ {s.name}</span>
			{/each}
			{#if !d.signatures.complete}
				{#each d.signatures.missing as g (g.id)}
					<Button
						size="sm"
						variant="outline"
						onclick={() => (
							(signing = { doc: d, guardian: g }),
							(declaration = false),
							(signOpen = true)
						)}
					>
						{m.issued_sign({ name: g.name })}
					</Button>
				{/each}
			{/if}
		</span>
	{:else}—{/if}
{/snippet}
{#snippet menu(d: D)}
	<RowMenu
		name={d.template_name}
		actions={[
			{
				label: m.issued_download({ name: d.template_name }),
				href: `/api/issued-documents/${d.id}/pdf`
			}
		]}
	/>
{/snippet}

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.issued_title()}</h2></Card.Title>
		<Card.Action>
			<Button size="sm" variant="outline" onclick={add}>
				<PlusIcon data-icon="inline-start" />
				{m.issued_new()}
			</Button>
		</Card.Action>
	</Card.Header>
	<Card.Content class="flex flex-col gap-3">
		{#if error}<ErrorAlert message={error} />{/if}
		{#if issued.length === 0}
			<EmptyState compact title={m.issued_empty()} />
		{:else}
			<DataTable
				rows={issued}
				key={(d) => d.id}
				name={(d) => d.template_name}
				label={m.issued_title()}
				{columns}
				{menu}
			/>
		{/if}
	</Card.Content>
</Card.Root>

<FormDialog bind:open wide title={m.issued_new()} submitLabel={m.issued_submit()} onsubmit={issue}>
	<div class="grid items-start gap-6 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
		<Field.FieldGroup>
			<Field.Field>
				<Field.FieldLabel for="issue-template">{m.issued_template()}</Field.FieldLabel>
				<Choice
					id="issue-template"
					items={templates.map((t) => ({ value: t.code, label: t.name }))}
					bind:value={code}
				/>
			</Field.Field>
			{#if chosen?.fields.length}
				<Field.FieldSet>
					<Field.FieldLegend variant="label">{m.issued_fields()}</Field.FieldLegend>
					<Field.FieldDescription>{m.issued_fields_hint()}</Field.FieldDescription>
					<Field.FieldGroup>
						<FieldValues fields={chosen.fields} bind:values />
					</Field.FieldGroup>
				</Field.FieldSet>
			{/if}
		</Field.FieldGroup>
		<div class="flex flex-col gap-2">
			<span class="text-sm font-medium">{m.issued_preview()}</span>
			{#if previewError}
				<ErrorAlert message={previewError} />
			{:else if preview}
				<DocumentPreview html={preview} paper={chosen?.paper ?? 'a4'} title={m.issued_preview()} />
			{/if}
		</div>
	</div>
</FormDialog>

<FormDialog
	bind:open={signOpen}
	title={signing ? m.issued_sign_title({ name: signing.guardian.name }) : ''}
	submitLabel={m.issued_sign_submit()}
	onsubmit={sign}
>
	<p class="text-sm">{signing?.doc.template_name}</p>
	{#if needsDeclaration}
		<Field.Field orientation="horizontal">
			<Checkbox id="sign-declaration" bind:checked={declaration} />
			<Field.FieldLabel for="sign-declaration" class="font-normal">
				{m.signatures_declaration()}
			</Field.FieldLabel>
		</Field.Field>
	{/if}
</FormDialog>
