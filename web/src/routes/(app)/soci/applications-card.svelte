<script lang="ts">
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import { reload } from '#lib/reload.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import AdmitteeFields from '#lib/components/membership/admittee-fields.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { date, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import {
		admitteeBody,
		applicationChannels,
		categoryName,
		channelName,
		noAdmittee
	} from '#lib/membership.js';

	let {
		applications,
		types
	}: { applications: Schemas['Application'][]; types: Schemas['MembershipType'][] } = $props();

	const name = (a: Schemas['Application']) =>
		a.representative_name
			? `${a.name} (${m.ms_representative({ name: a.representative_name })})`
			: a.name;

	// nuova domanda
	let creating = $state(false);
	let who = $state(noAdmittee());
	let form = $state({ type: '', category: '', channel: 'desk', on: '' });
	const chosen = $derived(types.find((t) => t.id === form.type));

	function create() {
		const first = types.find((t) => t.active);
		who = noAdmittee();
		form = {
			type: first?.id ?? '',
			category: first?.categories[0]?.code ?? '',
			channel: 'desk',
			on: today()
		};
		creating = true;
	}

	const submit = () =>
		api('/membership-applications', {
			method: 'POST',
			body: {
				...admitteeBody(who),
				membership_type_id: form.type,
				category: form.category,
				channel: form.channel,
				submitted_on: form.on && form.on !== today() ? form.on : null
			} satisfies Schemas['ApplicationInput']
		});

	// decisione o pagamento di una domanda
	let action = $state<{ app: Schemas['Application']; kind: 'approve' | 'reject' | 'pay' } | null>(
		null
	);
	let deciding = $state(false);
	let decision = $state({ on: '', ref: '', reason: '' });

	function open(app: Schemas['Application'], kind: 'approve' | 'reject' | 'pay') {
		action = { app, kind };
		decision = { on: today(), ref: '', reason: '' };
		deciding = true;
	}

	const decide = () => {
		const { app, kind } = action!;
		if (kind === 'pay')
			return api(`/membership-applications/${app.id}/payment`, {
				method: 'POST',
				body: { paid_on: decision.on } satisfies Schemas['Payment']
			});
		return api(`/membership-applications/${app.id}/decision`, {
			method: 'POST',
			body: {
				approve: kind === 'approve',
				decided_on: decision.on,
				decision_ref: decision.ref || null,
				rejection_reason: decision.reason || null
			} satisfies Schemas['Decision']
		});
	};

	// approvazione in blocco delle spuntate, con una data e una delibera per tutte
	let selected = $state<string[]>([]);
	// le domande decise nel frattempo escono dalla selezione
	$effect(() => {
		const open = new Set(applications.map((a) => a.id));
		if (selected.some((k) => !open.has(k))) selected = selected.filter((k) => open.has(k));
	});
	let approving = $state(false);
	let bulk = $state({ on: '', ref: '' });
	const bulkNeedsRef = $derived(
		applications.some((a) => selected.includes(a.id) && a.admission_mode === 'board_resolution')
	);
	function openBulk() {
		bulk = { on: today(), ref: '' };
		approving = true;
	}
	async function approveSelected() {
		const failed: string[] = [];
		let last = '';
		for (const app of applications.filter((a) => selected.includes(a.id))) {
			// chi entra col pagamento della quota non si approva: resta selezionato
			if (app.admission_mode === 'on_payment_with_ratification') {
				failed.push(app.id);
				last = m.apps_bulk_on_payment();
				continue;
			}
			try {
				await api(`/membership-applications/${app.id}/decision`, {
					method: 'POST',
					body: {
						approve: true,
						decided_on: bulk.on,
						decision_ref: bulk.ref || null,
						rejection_reason: null
					} satisfies Schemas['Decision']
				});
			} catch (e) {
				failed.push(app.id);
				last = e instanceof ApiError ? e.message : m.error_internal();
			}
		}
		selected = failed;
		if (failed.length) {
			// le approvate escono subito dalla tabella, anche se la finestra resta aperta
			await reload();
			throw new UserError(m.apps_bulk_failed({ count: failed.length, error: last }));
		}
	}

	// firma di un tutore di un minore: con «uno con dichiarazione» e più tutori la si chiede subito
	let signing = $state<{ app: Schemas['Application']; guardian: Schemas['GuardianRef'] } | null>(
		null
	);
	let signOpen = $state(false);
	let declaration = $state(false);
	const needsDeclaration = $derived(
		signing?.app.signatures.rule === 'one_with_declaration' &&
			signing.app.signatures.missing.length + signing.app.signatures.signed.length > 1
	);
	const sign = () =>
		api(`/membership-applications/${signing!.app.id}/signatures`, {
			method: 'POST',
			body: {
				guardian_id: signing!.guardian.id,
				declaration: needsDeclaration && declaration
			} satisfies Schemas['SignatureInput']
		});

	const titles = {
		approve: m.apps_approve_title,
		reject: m.apps_reject_title,
		pay: m.apps_pay_title
	};
	const columns: Column<Schemas['Application']>[] = [
		{ label: m.apps_col_applicant(), cell: nameCell, primary: true },
		{ label: m.members_type(), cell: typeCell, has: (a) => !!a.type_name },
		{ label: m.members_category(), cell: categoryCell, from: 'lg' },
		{ label: m.apps_col_submitted(), cell: submittedCell, from: 'lg' },
		{ label: m.apps_col_channel(), cell: channelCell, from: 'lg' },
		{ label: m.issued_signatures(), cell: signCell, has: (a) => !!a.signatures.rule }
	];
</script>

{#snippet nameCell(a: Schemas['Application'])}<span class="font-medium">{name(a)}</span>{/snippet}
{#snippet typeCell(a: Schemas['Application'])}{a.type_name ?? ''}{/snippet}
{#snippet categoryCell(a: Schemas['Application'])}
	{categoryName(types, a.category, a.membership_type_id)}
{/snippet}
{#snippet submittedCell(a: Schemas['Application'])}{date(a.submitted_at)}{/snippet}
{#snippet channelCell(a: Schemas['Application'])}{channelName(a.channel)}{/snippet}
{#snippet signCell(a: Schemas['Application'])}
	{#if a.signatures.rule}
		<span class="flex flex-wrap items-center gap-2 text-xs">
			<Badge variant={a.signatures.complete ? 'secondary' : 'outline'}>
				{a.signatures.complete ? m.issued_signed() : m.issued_unsigned()}
			</Badge>
			{#each a.signatures.signed as s (s.guardian_id)}
				<span class="text-muted-foreground">✓ {s.name}</span>
			{/each}
			{#if !a.signatures.complete}
				{#each a.signatures.missing as g (g.id)}
					<Button
						size="sm"
						variant="outline"
						onclick={() => (
							(signing = { app: a, guardian: g }),
							(declaration = false),
							(signOpen = true)
						)}
					>
						{m.issued_sign({ name: g.name })}
					</Button>
				{:else}
					<span class="text-muted-foreground">{m.signatures_none()}</span>
				{/each}
			{/if}
		</span>
	{/if}
{/snippet}
{#snippet menu(a: Schemas['Application'])}
	<RowMenu
		name={name(a)}
		actions={[
			a.admission_mode === 'on_payment_with_ratification'
				? { label: m.apps_paid(), onselect: () => open(a, 'pay') }
				: { label: m.apps_approve(), onselect: () => open(a, 'approve') },
			{ label: m.apps_reject(), onselect: () => open(a, 'reject') }
		]}
	/>
{/snippet}

<PageSection bare title={m.apps_title()}>
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={create} disabled={types.length === 0}>
			<PlusIcon data-icon="inline-start" />
			{m.apps_new()}
		</Button>
	{/snippet}
	{#if applications.length > 0}
		<DataTable
			rows={applications}
			key={(a) => a.id}
			{name}
			label={m.apps_title()}
			{columns}
			{menu}
			bind:selected
		/>
		<SelectionBar
			count={selected.length}
			label={m.apps_selected({ count: selected.length })}
			onclear={() => (selected = [])}
		>
			<Button size="sm" onclick={openBulk}>{m.apps_approve()}</Button>
		</SelectionBar>
	{:else}
		<!-- senza una riga la sezione sembrerebbe il titolo del libro soci che segue -->
		<EmptyState compact title={m.apps_none()} />
	{/if}
</PageSection>

<FormDialog bind:open={creating} title={m.apps_new()} onsubmit={submit}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="app-type">{m.members_type()}</Field.FieldLabel>
			<Choice
				id="app-type"
				items={types.filter((t) => t.active).map((t) => ({ value: t.id, label: t.name }))}
				bind:value={form.type}
				onchange={() => (form.category = chosen?.categories[0]?.code ?? '')}
			/>
		</Field.Field>
		<AdmitteeFields
			id="app-person"
			admitsEntities={chosen?.admits_entity_members ?? false}
			bind:value={who}
		/>
		<Field.Field>
			<Field.FieldLabel for="app-category">{m.members_category()}</Field.FieldLabel>
			{#if chosen?.categories.length}
				<Choice
					id="app-category"
					items={chosen.categories.map((c) => ({ value: c.code, label: c.name }))}
					bind:value={form.category}
				/>
			{:else}
				<Input id="app-category" required bind:value={form.category} />
			{/if}
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="app-channel">{m.apps_col_channel()}</Field.FieldLabel>
			<Choice
				id="app-channel"
				items={(['desk', 'paper'] as const).map((c) => ({
					value: c,
					label: applicationChannels[c]()
				}))}
				bind:value={form.channel}
			/>
		</Field.Field>
		<Field.Field class="max-w-48">
			<Field.FieldLabel for="app-on">{m.apps_col_submitted()}</Field.FieldLabel>
			<DatePicker id="app-on" max={today()} bind:value={form.on} />
			<Field.FieldDescription>{m.apps_submitted_on_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={deciding}
	title={action ? titles[action.kind]({ name: name(action.app) }) : ''}
	destructive={action?.kind === 'reject'}
	onsubmit={decide}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="decision-on">
				{action?.kind === 'pay' ? m.apps_paid_on() : m.apps_decided_on()}
			</Field.FieldLabel>
			<DatePicker id="decision-on" required bind:value={decision.on} />
		</Field.Field>
		{#if action?.kind !== 'pay'}
			<Field.Field>
				<Field.FieldLabel for="decision-ref">{m.apps_ref()}</Field.FieldLabel>
				<Input
					id="decision-ref"
					required={action?.app.admission_mode === 'board_resolution' && action.kind === 'approve'}
					bind:value={decision.ref}
				/>
			</Field.Field>
		{/if}
		{#if action?.kind === 'reject'}
			<Field.Field>
				<Field.FieldLabel for="decision-reason">{m.apps_reason()}</Field.FieldLabel>
				<Input id="decision-reason" required bind:value={decision.reason} />
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={approving}
	title={m.apps_approve()}
	description={m.apps_selected({ count: selected.length })}
	submitLabel={m.apps_approve()}
	onsubmit={approveSelected}
>
	<div class="grid gap-3 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="bulk-ref">{m.apps_ref()}</Field.FieldLabel>
			<Input id="bulk-ref" required={bulkNeedsRef} bind:value={bulk.ref} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="bulk-on">{m.apps_decided_on()}</Field.FieldLabel>
			<DatePicker id="bulk-on" required bind:value={bulk.on} />
		</Field.Field>
	</div>
</FormDialog>

<FormDialog
	bind:open={signOpen}
	title={signing ? m.issued_sign_title({ name: signing.guardian.name }) : ''}
	submitLabel={m.issued_sign_submit()}
	onsubmit={sign}
>
	<p class="text-sm">{signing ? name(signing.app) : ''}</p>
	{#if needsDeclaration}
		<Field.Field orientation="horizontal">
			<Checkbox id="app-sign-declaration" bind:checked={declaration} />
			<Field.FieldLabel for="app-sign-declaration" class="font-normal">
				{m.signatures_declaration()}
			</Field.FieldLabel>
		</Field.Field>
	{/if}
</FormDialog>
