<script lang="ts">
	import { untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FamilySwitch from '../../family-switch.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { cn } from '#lib/utils.js';
	import { enrollmentStatus } from '../../../(app)/offerte/status.js';
	import { chosen } from '../../famiglia.svelte.js';
	import type { PageProps } from './$types';

	/**
	 * L'iscrizione a un'attività, a passi: chi, scelte, informative, riepilogo dei costi. Più
	 * persone della famiglia si iscrivono insieme, ognuna con le sue scelte.
	 */
	let { data }: PageProps = $props();
	const offer = $derived(data.offer);
	const people = $derived(data.family.filter((p) => p.can_enroll));

	type Plan = { chosen: string[]; answers: Record<string, boolean> };
	// si parte dalla persona del selettore, o dall'unica che si può iscrivere, e la si segue
	// finché non si sceglie a mano chi iscrivere
	const first = $derived(
		people.find((p) => p.id === chosen.id) ?? (people.length === 1 ? people[0] : null)
	);
	let plans = $state<Record<string, Plan>>({});
	let manual = $state(false);
	$effect.pre(() => {
		if (manual) return;
		const keep = first && untrack(() => plans[first.id]);
		plans = first ? { [first.id]: keep || { chosen: [], answers: {} } } : {};
	});
	const picked = $derived(people.filter((p) => plans[p.id]));
	function togglePerson(id: string, on: boolean) {
		manual = true;
		if (on) plans[id] = { chosen: [], answers: {} };
		else delete plans[id];
	}
	function toggleChoice(plan: Plan, id: string, on: boolean) {
		plan.chosen = on ? [...plan.chosen, id] : plan.chosen.filter((c) => c !== id);
	}
	function pickChild(plan: Plan, o: Schemas['OfferOption'], parent: string, id: string) {
		const siblings = o.choices.filter((c) => c.parent === parent).map((c) => c.id);
		plan.chosen = [...plan.chosen.filter((c) => !siblings.includes(c)), ...(id ? [id] : [])];
	}

	// i passi: le scelte e le informative solo se l'offerta ne ha
	const steps = $derived(
		[
			{ key: 'who', label: m.portal_step_who() },
			offer.options.length ? { key: 'choices', label: m.portal_step_choices() } : null,
			data.notices.length ? { key: 'notices', label: m.portal_step_notices() } : null,
			{ key: 'summary', label: m.portal_step_summary() }
		].filter((s) => s !== null)
	);
	let step = $state(0);
	const current = $derived(steps[Math.min(step, steps.length - 1)].key);
	const accepted = $derived(
		picked.every((p) =>
			data.notices.filter((n) => n.required).every((n) => plans[p.id].answers[n.id])
		)
	);
	const canNext = $derived(
		current === 'who' ? picked.length > 0 : current === 'notices' ? accepted : true
	);
	function go(to: number) {
		step = to;
		scrollTo({ top: 0 });
	}

	// riepilogo: le voci obbligatorie (un addebito ciascuna) e i supplementi delle scelte
	const choiceById = $derived(
		new Map(offer.options.flatMap((o) => o.choices).map((c) => [c.id ?? '', c]))
	);
	const lines = (p: Schemas['PortalPerson']) => [
		...offer.prices.map((x) => ({ label: x.label, amount: x.amount_cents })),
		...plans[p.id].chosen.flatMap((id) => {
			const c = choiceById.get(id);
			return c?.price_cents ? [{ label: c.label, amount: c.price_cents }] : [];
		})
	];
	const sum = (p: Schemas['PortalPerson']) => lines(p).reduce((s, l) => s + l.amount, 0);
	const total = $derived(picked.reduce((s, p) => s + sum(p), 0));

	// la dichiarazione sull'altro genitore serve solo se un figlio che ha un altro tutore accetta
	// un'informativa che la chiede
	const needsDeclaration = $derived(
		picked.some(
			(p) =>
				p.relation === 'ward' &&
				p.other_guardian &&
				data.notices.some(
					(n) => n.guardian_signature_rule === 'one_with_declaration' && plans[p.id].answers[n.id]
				)
		)
	);
	let declaration = $state(false);
	let busy = $state(false);
	let results = $state<{ name: string; outcome?: Schemas['EnrollOutcome']; error?: string }[]>([]);
	async function confirm() {
		busy = true;
		results = [];
		for (const p of picked) {
			const plan = plans[p.id];
			const name = `${p.first_name} ${p.last_name}`;
			try {
				const outcome = await api<Schemas['EnrollOutcome']>('/portal/enroll', {
					method: 'POST',
					body: {
						person_id: p.id,
						offer_id: offer.id,
						choices: plan.chosen,
						declaration: needsDeclaration && declaration,
						consents: data.notices.map((n) => ({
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

<svelte:head><title>{offer.name} · {data.site.name}</title></svelte:head>

<PageHeader
	title={offer.name}
	crumbs={[{ label: m.portal_nav_catalog(), href: resolve('/portale/attivita') }]}
>
	{#snippet toolbar()}<FamilySwitch family={data.family} />{/snippet}
</PageHeader>

{#if results.length}
	<PageSection title={m.portal_enroll_done()}>
		<ul class="flex flex-col gap-4">
			{#each results as r (r.name)}
				<li class="flex flex-col gap-1">
					<span class="font-medium">{r.name}</span>
					{#if r.outcome}
						<span class="flex flex-wrap items-center gap-2 text-sm">
							<Chip tone={r.outcome.status === 'active' ? 'success' : 'muted'}
								>{enrollmentStatus[r.outcome.status]?.() ?? r.outcome.status}</Chip
							>
							{m.enrollments_amount({ amount: money(r.outcome.amount_cents) })}
						</span>
						{#each r.outcome.warnings as w (w)}
							<span class="text-sm text-muted-foreground">{w}</span>
						{/each}
					{:else if r.error}
						<ErrorAlert message={r.error} />
					{/if}
				</li>
			{/each}
		</ul>
		<div class="flex flex-col gap-2 sm:flex-row">
			<Button href={resolve('/portale/pagamenti')}>{m.portal_go_payments()}</Button>
			<Button variant="outline" href={`${resolve('/portale/agenda')}?vista=elenco`}
				>{m.portal_nav_mine()}</Button
			>
		</div>
	</PageSection>
{:else}
	{#if offer.description}
		<p class="text-sm whitespace-pre-line">{offer.description}</p>
	{/if}

	<ol class="flex gap-1.5" aria-label={m.portal_steps()}>
		{#each steps as s, i (s.key)}
			<li
				class={cn('h-1.5 flex-1 rounded-full', i <= step ? 'bg-primary' : 'bg-border')}
				aria-current={i === step ? 'step' : undefined}
			>
				<span class="sr-only">{s.label}</span>
			</li>
		{/each}
	</ol>

	<PageSection title={steps[step].label}>
		{#snippet description()}{m.portal_step_of({ n: step + 1, total: steps.length })}{/snippet}
		{#if current === 'who'}
			{#if people.length === 0}
				<EmptyState title={m.portal_enroll_nobody()} />
			{/if}
			<div class="-my-1 flex flex-col">
				{#each people as p (p.id)}
					<label class="flex min-h-14 items-center gap-3">
						<Checkbox checked={!!plans[p.id]} onCheckedChange={(on) => togglePerson(p.id, on)} />
						<PersonAvatar person={p} size={32} />
						<span>{p.first_name} {p.last_name}</span>
					</label>
				{/each}
			</div>
		{:else if current === 'choices'}
			{#each picked as p (p.id)}
				{@const plan = plans[p.id]}
				<div class="flex flex-col gap-4">
					{#if picked.length > 1}<h3 class="font-semibold">{p.first_name}</h3>{/if}
					{#each offer.options.filter((o) => !o.per_choice_of) as o (o.code)}
						<Field.FieldSet>
							<Field.FieldLegend variant="label">{o.label}</Field.FieldLegend>
							{#each o.choices as c (c.code)}
								<label class="flex min-h-11 items-center gap-3">
									<Checkbox
										checked={plan.chosen.includes(c.id!)}
										onCheckedChange={(on) => toggleChoice(plan, c.id!, on)}
									/>
									<span class="flex-1">{c.label}</span>
									{#if c.price_cents}<span class="text-sm text-muted-foreground tabular-nums"
											>+{money(c.price_cents)}</span
										>{/if}
								</label>
								{#each offer.options.filter((d) => d.per_choice_of === o.code) as d (d.code)}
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
				</div>
			{/each}
		{:else if current === 'notices'}
			{#each data.notices as n (n.id)}
				<div class="flex flex-col gap-2 rounded-md border p-3">
					<details>
						<summary class="flex min-h-11 cursor-pointer items-center font-medium"
							>{n.title}</summary
						>
						<p class="mt-2 text-sm whitespace-pre-line text-muted-foreground">{n.body}</p>
					</details>
					{#each picked as p (p.id)}
						<label class="flex min-h-11 items-center gap-3 text-sm">
							<Checkbox
								checked={!!plans[p.id].answers[n.id]}
								onCheckedChange={(on) => (plans[p.id].answers[n.id] = on)}
							/>
							{n.required ? m.portal_notice_accept() : m.portal_notice_consent()}{picked.length > 1
								? ` · ${p.first_name}`
								: ''}
						</label>
					{/each}
				</div>
			{/each}
			{#if !accepted}<p class="text-sm text-muted-foreground">{m.portal_notice_missing()}</p>{/if}
		{:else}
			{#each picked as p (p.id)}
				<div class="flex flex-col gap-1">
					{#if picked.length > 1}<h3 class="font-semibold">{p.first_name} {p.last_name}</h3>{/if}
					<ul class="flex flex-col divide-y text-sm">
						{#each lines(p) as l, i (i)}
							<li class="flex justify-between gap-3 py-2">
								<span>{l.label}</span>
								<span class="tabular-nums">{money(l.amount)}</span>
							</li>
						{/each}
						{#if picked.length > 1}
							<li class="flex justify-between gap-3 py-2 font-medium">
								<span>{m.portal_subtotal()}</span>
								<span class="tabular-nums">{money(sum(p))}</span>
							</li>
						{/if}
					</ul>
				</div>
			{/each}
			<p class="flex justify-between gap-3 border-t pt-3 text-base font-semibold">
				<span>{m.portal_total()}</span>
				<span class="tabular-nums">{money(total)}</span>
			</p>
			<p class="text-sm text-muted-foreground">{m.portal_total_hint()}</p>
			{#if needsDeclaration}
				<label class="flex min-h-11 items-center gap-3 text-sm">
					<Checkbox bind:checked={declaration} />
					{m.portal_enroll_declaration()}
				</label>
			{/if}
			<p class="text-sm text-muted-foreground">{m.portal_enroll_sign()}</p>
		{/if}
	</PageSection>

	<!-- i pulsanti dei passi: sul telefono in una barra flottante sopra il menu, sul computer
		fissi in fondo da bordo a bordo, come quelli dei moduli del back-office -->
	<div class="h-14 md:hidden" aria-hidden="true"></div>
	<div
		data-bleed
		class="fixed inset-x-3 bottom-[calc(5.75rem+env(safe-area-inset-bottom))] z-20 rounded-2xl border bg-background/95 p-2 shadow-lg backdrop-blur md:sticky md:bottom-0 md:z-10 md:mx-[calc(50%-50cqw-1.5rem)] md:rounded-none md:border-0 md:border-t md:px-6 md:py-3 md:shadow-none"
	>
		<!-- i pulsanti in colonna col contenuto, come nella prenotazione -->
		<div
			class="mx-auto flex w-full max-w-7xl flex-row-reverse gap-2 [&>*]:flex-1 md:[&>*]:flex-none"
		>
			{#if current === 'summary'}
				<Button
					disabled={busy || !accepted || !picked.length || (needsDeclaration && !declaration)}
					onclick={confirm}
				>
					{m.portal_enroll_confirm()}
				</Button>
			{:else}
				<Button disabled={!canNext} onclick={() => go(step + 1)}>
					{m.portal_next()}
				</Button>
			{/if}
			{#if step > 0}
				<Button variant="outline" class="md:mr-auto" onclick={() => go(step - 1)}>
					{m.portal_previous()}
				</Button>
			{/if}
		</div>
	</div>
{/if}
