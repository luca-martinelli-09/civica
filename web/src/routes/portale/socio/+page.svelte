<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import FamilyAvatar from '../family-avatar.svelte';
	import type { PageProps } from './$types';

	/**
	 * La domanda di ammissione dall'area personale, per sé o per un figlio: la segreteria la trova
	 * fra quelle da decidere, col canale «online».
	 */
	let { data }: PageProps = $props();
	const types = $derived(data.applications.types);
	const people = $derived(data.family.filter((p) => p.can_enroll));
	const status = (id: string) => data.applications.people.find((p) => p.person_id === id);

	let typeId = $state('');
	let personId = $state('');
	let category = $state('');
	let declaration = $state(false);
	let busy = $state(false);
	let error = $state<string | null>(null);

	$effect.pre(() => {
		if (!types.some((t) => t.id === typeId)) typeId = types[0]?.id ?? '';
	});
	const kind = $derived(types.find((t) => t.id === typeId));
	const categories = $derived(kind?.categories ?? []);
	$effect.pre(() => {
		if (!categories.some((c) => c.code === category)) category = categories[0]?.code ?? '';
	});

	/** Perché una persona non può fare domanda per l'entità del tipo scelto, se non può. */
	const blocked = (id: string) => {
		const s = status(id);
		if (!kind || !s) return null;
		if (s.member_of.includes(kind.legal_entity_id)) return m.portal_membership_member();
		const pending = s.pending.find((p) => p.legal_entity_id === kind.legal_entity_id);
		return pending ? m.portal_membership_pending({ date: date(pending.submitted_at) }) : null;
	};
	$effect.pre(() => {
		if (!people.some((p) => p.id === personId && !blocked(p.id)))
			personId = people.find((p) => !blocked(p.id))?.id ?? '';
	});
	const who = $derived(people.find((p) => p.id === personId));
	const needsDeclaration = $derived(
		who?.relation === 'ward' &&
			who.other_guardian &&
			kind?.guardian_signature_rule === 'one_with_declaration'
	);

	async function send() {
		busy = true;
		error = null;
		try {
			await api('/portal/membership-applications', {
				method: 'POST',
				body: {
					person_id: personId,
					membership_type_id: typeId,
					category,
					declaration: needsDeclaration && declaration
				} satisfies Schemas['PortalMembershipApplication']
			});
			toast(m.portal_membership_sent());
			declaration = false;
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{m.portal_membership_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_membership_title()} description={m.portal_membership_intro()} />

{#if !types.length}
	<EmptyState title={m.portal_membership_none()} />
{:else if !people.length}
	<EmptyState title={m.portal_enroll_nobody()} />
{:else}
	<PageSection title={m.portal_membership_title()}>
		{#if error}<ErrorAlert message={error} />{/if}
		<Field.FieldGroup>
			{#if types.length > 1}
				<Field.Field>
					<Field.FieldLabel id="membership-type">{m.portal_membership_type()}</Field.FieldLabel>
					<Choice
						aria-labelledby="membership-type"
						items={types.map((t) => ({ value: t.id, label: t.name }))}
						bind:value={typeId}
					/>
				</Field.Field>
			{/if}
			<Field.FieldSet>
				<Field.FieldLegend variant="label">{m.portal_membership_who()}</Field.FieldLegend>
				<RadioGroup.Root bind:value={personId} class="-my-1 flex flex-col gap-0">
					{#each people as p (p.id)}
						{@const reason = blocked(p.id)}
						<label class="flex min-h-14 items-center gap-3">
							<RadioGroup.Item value={p.id} disabled={!!reason} />
							<FamilyAvatar person={p} family={data.family} size={32} />
							<span class="flex-1">{p.first_name} {p.last_name}</span>
							{#if reason}<Chip tone="muted">{reason}</Chip>{/if}
						</label>
					{/each}
				</RadioGroup.Root>
			</Field.FieldSet>
			{#if categories.length > 1}
				<Field.Field>
					<Field.FieldLabel id="membership-category"
						>{m.portal_membership_category()}</Field.FieldLabel
					>
					<Choice
						aria-labelledby="membership-category"
						items={categories.map((c) => ({ value: c.code, label: c.name }))}
						bind:value={category}
					/>
				</Field.Field>
			{/if}
			{#if needsDeclaration}
				<label class="flex min-h-11 items-center gap-3 text-sm">
					<Checkbox bind:checked={declaration} />
					{m.portal_enroll_declaration()}
				</label>
			{/if}
		</Field.FieldGroup>
		<div>
			<Button
				disabled={busy || !personId || !category || (needsDeclaration && !declaration)}
				onclick={send}
			>
				{m.portal_membership_submit()}
			</Button>
		</div>
	</PageSection>
{/if}
