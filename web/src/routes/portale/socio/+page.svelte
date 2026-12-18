<script lang="ts">
	import { tick } from 'svelte';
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
	import { clearFieldErrors, formError, markFields } from '#lib/field-errors.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import {
		emptySignup,
		formBody,
		missingFields,
		signupControlId,
		stepWith,
		type SignupForm
	} from '#lib/signup.js';
	import { toast } from '#lib/toast.svelte.js';
	import StepFields from '../../registrati/step-fields.svelte';
	import FamilyAvatar from '../family-avatar.svelte';
	import type { PageProps } from './$types';

	/**
	 * La domanda di ammissione dall'area personale, per sé o per un figlio: prima tessera, persona
	 * e categoria, poi gli step scelti dall'ente, coi dati della scheda già compilati. La segreteria
	 * la trova fra quelle da decidere, col canale «online».
	 */
	let { data }: PageProps = $props();
	const types = $derived(data.applications.types);
	const steps = $derived(data.applications.steps);
	const people = $derived(data.family.filter((p) => p.can_enroll));
	const status = (id: string) => data.applications.people.find((p) => p.person_id === id);

	let typeId = $state('');
	let personId = $state('');
	let category = $state('');
	let declaration = $state(false);
	let busy = $state(false);
	let error = $state<string | null>(null);
	/** 0 = tessera e persona, poi gli step dell'ente. */
	let at = $state(0);
	// svelte-ignore state_referenced_locally
	let form = $state<SignupForm>(emptySignup(data.applications.steps));
	let element = $state<HTMLFormElement>();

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
	// la dichiarazione sull'altro genitore: la chiede il tipo di tessera o un'informativa del modulo
	const needsDeclaration = $derived(
		who?.relation === 'ward' &&
			who.other_guardian &&
			(kind?.guardian_signature_rule === 'one_with_declaration' ||
				steps.some((s) => s.items.some((i) => i.type === 'consent')))
	);
	const step = $derived(at > 0 ? steps[at - 1] : undefined);
	const last = $derived(at === steps.length);
	const manyEntities = $derived(
		new Set(
			steps
				.flatMap((s) => s.items)
				.flatMap((i) => (i.type === 'consent' ? i.notices.map((n) => n.entity_name) : []))
		).size > 1
	);

	/** Il modulo coi dati della scheda della persona scelta. */
	function prefill() {
		const v = status(personId)?.values;
		const empty = emptySignup(steps);
		if (!v) return empty;
		const text = (x: string | null | undefined) => x ?? '';
		return {
			...empty,
			person: {
				first_name: v.first_name,
				last_name: v.last_name,
				email: text(v.email),
				phone: text(v.phone),
				sex: text(v.sex),
				birth_date: text(v.birth_date),
				birth_place: text(v.birth_place),
				birth_country: text(v.birth_country),
				tax_code: text(v.tax_code),
				citizenship: text(v.citizenship),
				street: text(v.street),
				postal_code: text(v.postal_code),
				city: text(v.city),
				province: text(v.province),
				country: v.country || 'IT'
			},
			custom: { ...empty.custom, ...(v.custom as Record<string, unknown>) }
		};
	}

	async function go(to: number) {
		error = null;
		if (element) clearFieldErrors(element);
		if (at === 0 && to === 1) form = prefill();
		at = to;
		await tick();
		window.scrollTo({ top: 0 });
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!element) return;
		clearFieldErrors(element);
		error = null;
		if (step) {
			const missing = missingFields(step, form);
			if (missing.length) {
				const texts = missing.map((f): [string, string] => [
					signupControlId(f),
					f.startsWith('consents.')
						? m.error_family_signup_consent_required()
						: m.signup_family_required()
				]);
				markFields(element, texts).marked[0]?.focus();
				return;
			}
		}
		if (!last) return go(at + 1);
		busy = true;
		try {
			await api('/portal/membership-applications', {
				method: 'POST',
				body: {
					...formBody(steps, form),
					person_id: personId,
					membership_type_id: typeId,
					category,
					declaration: needsDeclaration && declaration
				} satisfies Schemas['PortalMembershipApplication']
			});
			toast(m.portal_membership_sent());
			declaration = false;
			at = 0;
			await invalidateAll();
		} catch (e) {
			await showError(e);
		} finally {
			busy = false;
		}
	}

	/** Gli errori dell'API riportano allo step del primo campo sbagliato. */
	async function showError(e: unknown) {
		if (e instanceof ApiError && e.fields) {
			const there = stepWith(steps, Object.keys(e.fields));
			if (there >= 0 && there + 1 !== at) await go(there + 1);
			const codes = Object.entries(e.fields).map(([f, code]) => [signupControlId(f), code]);
			e = new ApiError(e.status, e.code, e.detail, Object.fromEntries(codes));
		}
		error = element
			? formError(e, element)
			: e instanceof ApiError
				? e.message
				: m.error_internal();
	}
</script>

<svelte:head><title>{m.portal_membership_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_membership_title()} description={m.portal_membership_intro()} />

{#if !types.length}
	<EmptyState title={m.portal_membership_none()} />
{:else if !people.length}
	<EmptyState title={m.portal_enroll_nobody()} />
{:else}
	<form novalidate bind:this={element} onsubmit={submit} class="flex flex-col gap-6">
		<PageSection title={step ? step.title : m.portal_membership_title()}>
			{#snippet description()}{#if steps.length}{m.portal_step_of({
						n: at + 1,
						total: steps.length + 1
					})}{/if}{/snippet}
			{#if error}<ErrorAlert message={error} />{/if}
			{#if step}
				{#if step.text}
					<p class="text-sm break-words whitespace-pre-line text-muted-foreground">{step.text}</p>
				{/if}
				{#key step.id}
					<StepFields {step} {manyEntities} signup={false} bind:form />
				{/key}
			{:else}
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
				</Field.FieldGroup>
			{/if}
			{#if last && needsDeclaration}
				<label class="flex min-h-11 items-center gap-3 text-sm">
					<Checkbox bind:checked={declaration} />
					{m.portal_enroll_declaration()}
				</label>
			{/if}
		</PageSection>
		<div class="flex flex-row-reverse gap-2">
			<Button
				type="submit"
				disabled={busy || !personId || !category || (last && needsDeclaration && !declaration)}
			>
				{last ? m.portal_membership_submit() : m.portal_next()}
			</Button>
			{#if at > 0}
				<Button variant="outline" class="mr-auto" onclick={() => go(at - 1)}>
					{m.portal_previous()}
				</Button>
			{/if}
		</div>
	</form>
{/if}
