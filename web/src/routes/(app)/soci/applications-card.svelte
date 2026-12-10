<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import AdmitteeFields from '#lib/components/membership/admittee-fields.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { admitteeBody, categoryName, noAdmittee } from '#lib/membership.js';

	let {
		applications,
		types
	}: { applications: Schemas['Application'][]; types: Schemas['MembershipType'][] } = $props();

	const today = () => new Date().toISOString().slice(0, 10);
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const name = (a: Schemas['Application']) =>
		a.representative_name
			? `${a.name} (${m.ms_representative({ name: a.representative_name })})`
			: a.name;

	// nuova domanda
	let creating = $state(false);
	let who = $state(noAdmittee());
	let form = $state({ type: '', category: '' });
	const chosen = $derived(types.find((t) => t.id === form.type));

	function create() {
		const first = types.find((t) => t.active);
		who = noAdmittee();
		form = { type: first?.id ?? '', category: first?.categories[0]?.code ?? '' };
		creating = true;
	}

	const submit = () =>
		api('/membership-applications', {
			method: 'POST',
			body: {
				...admitteeBody(who),
				membership_type_id: form.type,
				category: form.category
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

	const titles = {
		approve: m.apps_approve_title,
		reject: m.apps_reject_title,
		pay: m.apps_pay_title
	};
</script>

<PageSection title={m.apps_title()}>
	{#if applications.length > 0}
		<div>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each applications as a (a.id)}
					<li class="flex flex-wrap items-center gap-3 px-3 py-2">
						<div class="flex min-w-0 flex-1 flex-col">
							<span class="font-medium">{name(a)}</span>
							<span class="text-xs text-muted-foreground">
								{a.type_name ?? ''} · {categoryName(types, a.category, a.membership_type_id)} · {m.apps_submitted(
									{
										date: date(a.submitted_at)
									}
								)}
							</span>
						</div>
						{#if a.admission_mode === 'on_payment_with_ratification'}
							<Button size="sm" onclick={() => open(a, 'pay')}>{m.apps_paid()}</Button>
						{:else}
							<Button size="sm" onclick={() => open(a, 'approve')}>{m.apps_approve()}</Button>
						{/if}
						<Button size="sm" variant="ghost" onclick={() => open(a, 'reject')}>
							{m.apps_reject()}
						</Button>
					</li>
				{/each}
			</ul>
		</div>
	{/if}
	<div class="flex flex-wrap items-center gap-2">
		<Button variant="outline" onclick={create} disabled={types.length === 0}>
			<PlusIcon data-icon="inline-start" />
			{m.apps_new()}
		</Button>
	</div>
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
