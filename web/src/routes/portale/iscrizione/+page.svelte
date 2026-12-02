<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { enrollmentStatus } from '../../(app)/offerte/status.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	/** Iscrizione online di una o più persone della famiglia, ognuna alla sua attività. */
	const people = $derived(data.family.filter((p) => p.can_enroll));
	type Plan = { offer: string; chosen: string[]; answers: Record<string, boolean> };
	let plans = $state<Record<string, Plan>>({});
	let results = $state<{ name: string; outcome?: Schemas['EnrollOutcome']; error?: string }[]>([]);
	let busy = $state(false);
	let declaration = $state(false);

	// informative dell'entità di ogni offerta scelta: privacy e regolamento da accettare
	const required = ['privacy', 'regulation'];
	let notices = $state<Record<string, Schemas['Notice'][]>>({});
	$effect(() => {
		for (const plan of Object.values(plans)) {
			const offer = plan.offer;
			if (!offer || notices[offer]) continue;
			notices[offer] = [];
			api<Schemas['Notice'][]>(`/portal/offers/${offer}/notices`).then((n) => (notices[offer] = n));
		}
	});
	const ready = $derived(
		Object.values(plans).every((plan) =>
			(notices[plan.offer] ?? [])
				.filter((n) => required.includes(n.kind))
				.every((n) => plan.answers[n.id])
		)
	);

	const offerOf = (id: string) => data.offers.find((o) => o.id === id);
	function togglePerson(id: string, on: boolean) {
		if (on) plans[id] = { offer: data.offers[0]?.id ?? '', chosen: [], answers: {} };
		else delete plans[id];
	}
	function toggleChoice(plan: Plan, id: string, on: boolean) {
		plan.chosen = on ? [...plan.chosen, id] : plan.chosen.filter((c) => c !== id);
	}
	function pickChild(plan: Plan, o: Schemas['OfferOption'], parent: string, id: string) {
		const siblings = o.choices.filter((c) => c.parent === parent).map((c) => c.id);
		plan.chosen = [...plan.chosen.filter((c) => !siblings.includes(c)), ...(id ? [id] : [])];
	}

	async function confirm() {
		busy = true;
		results = [];
		for (const p of people.filter((p) => plans[p.id])) {
			const plan = plans[p.id];
			const name = `${p.first_name} ${p.last_name}`;
			try {
				const outcome = await api<Schemas['EnrollOutcome']>('/portal/enroll', {
					method: 'POST',
					body: {
						person_id: p.id,
						offer_id: plan.offer,
						choices: plan.chosen,
						declaration,
						consents: (notices[plan.offer] ?? []).map((n) => ({
							notice_id: n.id,
							granted: !!plan.answers[n.id]
						}))
					} satisfies Schemas['PortalEnroll']
				});
				results.push({ name, outcome });
			} catch (e) {
				results.push({
					name,
					error:
						e instanceof ApiError
							? [e.message, e.detail].filter(Boolean).join(' · ')
							: m.error_internal()
				});
			}
		}
		busy = false;
	}
</script>

<svelte:head><title>{m.portal_enroll_title()}</title></svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl font-[650] tracking-[-0.02em]">{m.portal_enroll_title()}</h1>
	<p class="text-muted-foreground">{m.portal_enroll_description()}</p>
</header>

{#if results.length}
	<Card.Root>
		<Card.Header><Card.Title><h2>{m.portal_enroll_done()}</h2></Card.Title></Card.Header>
		<Card.Content class="flex flex-col gap-3">
			{#each results as r (r.name)}
				<div class="flex flex-col gap-1">
					<span class="font-medium">{r.name}</span>
					{#if r.outcome}
						<span class="flex flex-wrap items-center gap-2 text-sm">
							<Badge variant="outline"
								>{enrollmentStatus[r.outcome.status]?.() ?? r.outcome.status}</Badge
							>
							{m.enrollments_amount({ amount: money(r.outcome.amount_cents) })}
						</span>
					{:else if r.error}
						<ErrorAlert message={r.error} />
					{/if}
				</div>
			{/each}
			<Button class="w-full sm:w-auto sm:self-start" href={resolve('/portale')}
				>{m.portal_back()}</Button
			>
		</Card.Content>
	</Card.Root>
{:else if data.offers.length === 0}
	<p class="text-muted-foreground">{m.portal_no_offers()}</p>
{:else}
	<Card.Root>
		<Card.Header><Card.Title><h2>{m.portal_enroll_who()}</h2></Card.Title></Card.Header>
		<Card.Content class="flex flex-col gap-2">
			{#each people as p (p.id)}
				<label class="flex min-h-12 items-center gap-3">
					<Checkbox checked={!!plans[p.id]} onCheckedChange={(on) => togglePerson(p.id, on)} />
					<span>{p.first_name} {p.last_name}</span>
				</label>
			{/each}
		</Card.Content>
	</Card.Root>

	{#each people.filter((p) => plans[p.id]) as p (p.id)}
		{@const plan = plans[p.id]}
		{@const offer = offerOf(plan.offer)}
		<Card.Root>
			<Card.Header><Card.Title><h2>{p.first_name} {p.last_name}</h2></Card.Title></Card.Header>
			<Card.Content class="flex flex-col gap-4">
				<Field.Field>
					<Field.FieldLabel for="offer-{p.id}">{m.portal_enroll_offer()}</Field.FieldLabel>
					<Choice
						id="offer-{p.id}"
						items={data.offers.map((o) => ({
							value: o.id,
							label: `${o.name}${o.base_cents ? ` · ${money(o.base_cents)}` : ''}`
						}))}
						value={plan.offer}
						onchange={(v) => ((plan.offer = v), (plan.chosen = []), (plan.answers = {}))}
					/>
					{#if offer?.description}
						<Field.FieldDescription>{offer.description}</Field.FieldDescription>
					{/if}
				</Field.Field>
				{#each (offer?.options ?? []).filter((o) => !o.per_choice_of) as o (o.code)}
					<Field.FieldSet>
						<Field.FieldLegend variant="label">{o.label}</Field.FieldLegend>
						{#each o.choices as c (c.code)}
							<label class="flex min-h-11 items-center gap-3">
								<Checkbox
									checked={plan.chosen.includes(c.id!)}
									onCheckedChange={(on) => toggleChoice(plan, c.id!, on)}
								/>
								<span class="flex-1">{c.label}</span>
								{#if c.price_cents}<span class="text-sm text-muted-foreground"
										>+{money(c.price_cents)}</span
									>{/if}
							</label>
							{#each (offer?.options ?? []).filter((d) => d.per_choice_of === o.code) as d (d.code)}
								{#if plan.chosen.includes(c.id!)}
									<Choice
										class="ml-8 w-auto"
										aria-label={`${d.label} · ${c.label}`}
										items={[
											{ value: '', label: `${d.label}…` },
											...d.choices
												.filter((k) => k.parent === c.code)
												.map((k) => ({ value: k.id!, label: k.label }))
										]}
										value={plan.chosen.find((x) =>
											d.choices.some((k) => k.id === x && k.parent === c.code)
										) ?? ''}
										onchange={(v) => pickChild(plan, d, c.code, v)}
									/>
								{/if}
							{/each}
						{/each}
					</Field.FieldSet>
				{/each}
				{#each notices[plan.offer] ?? [] as n (n.id)}
					<div class="flex flex-col gap-1 rounded-md border p-3">
						<details>
							<summary class="cursor-pointer font-medium">{n.title}</summary>
							<p class="mt-2 text-sm whitespace-pre-line text-muted-foreground">{n.body}</p>
						</details>
						<label class="flex min-h-11 items-center gap-3 text-sm">
							<Checkbox
								checked={!!plan.answers[n.id]}
								onCheckedChange={(on) => (plan.answers[n.id] = on)}
							/>
							{required.includes(n.kind) ? m.portal_notice_accept() : m.portal_notice_consent()}
						</label>
					</div>
				{/each}
			</Card.Content>
		</Card.Root>
	{/each}

	{#if Object.keys(plans).length}
		<label class="flex min-h-11 items-center gap-3 text-sm">
			<Checkbox bind:checked={declaration} />
			{m.portal_enroll_declaration()}
		</label>
		<p class="text-sm text-muted-foreground">{m.portal_enroll_sign()}</p>
		<Button class="w-full" disabled={busy || !ready} onclick={confirm}>
			{m.portal_enroll_confirm()}
		</Button>
		{#if !ready}<p class="text-sm text-muted-foreground">{m.portal_notice_missing()}</p>{/if}
	{/if}
{/if}
