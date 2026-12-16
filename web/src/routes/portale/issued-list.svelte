<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import PenLineIcon from '@lucide/svelte/icons/pen-line';
	import { api, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import DocumentRow from './document-row.svelte';

	/**
	 * I documenti che la segreteria ha emesso a una persona della famiglia (attestati e simili):
	 * si apre o si scarica il PDF e, se il documento chiede la firma di un tutore, chi accede firma qui.
	 */
	let {
		person,
		docs,
		signer
	}: {
		person: Schemas['PortalPerson'];
		docs: Schemas['IssuedDocument'][];
		/** Chi accede, se è nell'anagrafica: solo lui può firmare, e solo se è tra i tutori che mancano. */
		signer?: string;
	} = $props();

	let open = $state(false);
	let signing = $state<Schemas['IssuedDocument'] | null>(null);
	let declaration = $state(false);
	// con la regola "uno con dichiarazione" e un altro tutore, chi firma dichiara che è d'accordo
	const needsDeclaration = $derived(
		signing?.signatures.rule === 'one_with_declaration' && person.other_guardian
	);
	const canSign = (d: Schemas['IssuedDocument']) =>
		!!signer && !d.signatures.complete && d.signatures.missing.some((g) => g.id === signer);
	const sign = () =>
		api(`/portal/issued-documents/${signing!.id}/signatures`, {
			method: 'POST',
			body: {
				declaration: needsDeclaration && declaration
			} satisfies Schemas['PortalSignatureInput']
		});
</script>

<ul class="flex flex-col divide-y">
	{#each docs as d (d.id)}
		{@const pdf = `/api/issued-documents/${d.id}/pdf`}
		<DocumentRow
			name={d.template_name}
			meta={m.portal_issued_meta({ date: date(d.issued_at), code: d.verification_code })}
			status={d.signatures.rule ? status : undefined}
			actions={[{ label: m.req_download(), href: pdf, download: true }]}
		>
			{#snippet action()}
				{#if canSign(d)}
					<Button size="sm" onclick={() => ((signing = d), (declaration = false), (open = true))}>
						<PenLineIcon data-icon="inline-start" />
						{m.portal_issued_sign()}
					</Button>
				{:else}
					<Button
						size="sm"
						variant="outline"
						href={pdf}
						target="_blank"
						aria-label={m.money_open_offer({ name: d.template_name })}
					>
						{m.portal_open()}
					</Button>
				{/if}
			{/snippet}
		</DocumentRow>
		{#snippet status()}
			<Chip tone={d.signatures.complete ? 'success' : 'warning'}>
				{d.signatures.complete ? m.issued_signed() : m.issued_unsigned()}
			</Chip>
		{/snippet}
	{/each}
</ul>

<FormDialog
	bind:open
	title={m.portal_issued_sign_title()}
	description={signing
		? m.portal_issued_sign_hint({
				name: signing.template_name,
				person: `${person.first_name} ${person.last_name}`
			})
		: undefined}
	submitLabel={m.issued_sign_submit()}
	onsubmit={sign}
>
	{#if signing}
		<Button
			variant="outline"
			class="self-start"
			href="/api/issued-documents/{signing.id}/pdf"
			target="_blank"
		>
			<FileDownIcon data-icon="inline-start" />
			{m.portal_issued_read()}
		</Button>
	{/if}
	{#if needsDeclaration}
		<Field.Field orientation="horizontal">
			<Checkbox id="portal-sign-declaration" required bind:checked={declaration} />
			<Field.FieldLabel for="portal-sign-declaration" class="font-normal">
				{m.signatures_declaration()}
			</Field.FieldLabel>
		</Field.Field>
	{/if}
</FormDialog>
