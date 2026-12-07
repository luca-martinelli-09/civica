<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import PhotoField from '#lib/components/app/photo-field.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { enrollmentStatus } from '../../../(app)/offerte/status.js';
	import type { PageProps } from './$types';
	import DocumentsCard from './documents-card.svelte';
	import RegisterCard from './register-card.svelte';

	let { data }: PageProps = $props();
	const d = $derived(data.detail);
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

	// rate ancora da pagare, dalla più vicina
	const open = $derived(
		d.charges
			.filter((c) => !c.cancelled)
			.flatMap((c) =>
				c.installments
					.filter((i) => !i.cancelled && i.paid_cents < i.amount_cents)
					.map((i) => ({ ...i, description: c.description, left: i.amount_cents - i.paid_cents }))
			)
			.sort((a, b) => a.due_date.localeCompare(b.due_date))
	);
	let picked = $state<string[]>([]);
	const total = $derived(open.filter((i) => picked.includes(i.id)).reduce((s, i) => s + i.left, 0));
	let error = $state<string | null>(null);
	let busy = $state(false);

	async function pay() {
		busy = true;
		error = null;
		try {
			const checkout = await api<Schemas['Checkout']>('/portal/pay', {
				method: 'POST',
				body: { installment_ids: picked } satisfies Schemas['PortalPay']
			});
			location.assign(checkout.checkout_url);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			busy = false;
		}
	}
</script>

<svelte:head><title>{d.person.first_name} {d.person.last_name}</title></svelte:head>

<h1 class="text-2xl font-[650] tracking-[-0.02em]">{d.person.first_name} {d.person.last_name}</h1>

<PhotoField subject={d.person} path="/portal/people/{d.person.id}/photo" />

{#each data.cards as card (card.code)}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{card.entity_name}</h2></Card.Title>
			<Card.Description>
				{m.card_number({ number: card.member_number })}{card.type_name
					? ` · ${card.type_name}`
					: ''}
			</Card.Description>
		</Card.Header>
		<Card.Content class="flex flex-col items-center gap-3">
			<!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG del QR generato dal server, senza testo dell'utente -->
			<div class="size-48 rounded-lg bg-white p-2">{@html card.qr_svg}</div>
			<Badge variant={card.valid ? 'default' : 'destructive'}>
				{card.valid ? m.card_valid() : m.card_not_valid()}
			</Badge>
			<p class="text-center text-sm text-muted-foreground">
				{card.status_label ?? ''}
				{#if card.covered_until}· {m.card_until({ date: date(card.covered_until) })}{/if}
			</p>
			<Button
				variant="outline"
				size="sm"
				href="/api/portal/people/{d.person.id}/cards/{card.code}/pdf"
				download
			>
				<FileDownIcon data-icon="inline-start" />
				{m.card_print()}
			</Button>
		</Card.Content>
	</Card.Root>
{/each}

<Card.Root>
	<Card.Header><Card.Title><h2>{m.portal_enrollments()}</h2></Card.Title></Card.Header>
	<Card.Content>
		{#if d.enrollments.length === 0}
			<p class="text-sm text-muted-foreground">{m.portal_no_enrollments()}</p>
		{:else}
			<ul class="flex flex-col gap-3">
				{#each d.enrollments as e (e.id)}
					<li class="flex items-start justify-between gap-2">
						<span>
							<span class="block font-medium">{e.offer_name}</span>
							{#if e.choices.length}
								<span class="text-sm text-muted-foreground">{e.choices.join(' · ')}</span>
							{/if}
						</span>
						<Badge variant="outline">{enrollmentStatus[e.status]?.() ?? e.status}</Badge>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>

<RegisterCard person={d.person.id} lessons={data.lessons} recoveries={data.recoveries} />

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.portal_to_pay()}</h2></Card.Title>
		{#if open.length && d.person.can_pay}
			<Card.Description>{m.portal_pick_hint()}</Card.Description>
		{/if}
	</Card.Header>
	<Card.Content class="flex flex-col gap-3">
		{#if open.length === 0}
			<p class="text-sm text-muted-foreground">{m.portal_nothing_due()}</p>
		{:else}
			<ul class="flex flex-col gap-1">
				{#each open as i (i.id)}
					<li>
						<label class="flex min-h-12 items-center gap-3">
							{#if d.person.can_pay}
								<Checkbox
									checked={picked.includes(i.id)}
									onCheckedChange={(on) =>
										(picked = on ? [...picked, i.id] : picked.filter((x) => x !== i.id))}
								/>
							{/if}
							<span class="flex-1">
								<span class="block">{i.description}</span>
								<span class="text-sm text-muted-foreground"
									>{m.portal_due({ date: date(i.due_date) })}</span
								>
							</span>
							<span class="tabular-nums">{money(i.left)}</span>
						</label>
					</li>
				{/each}
			</ul>
			{#if error}<ErrorAlert message={error} />{/if}
			{#if d.person.can_pay}
				<Button
					class="w-full sm:w-auto sm:self-end"
					disabled={busy || picked.length === 0}
					onclick={pay}
				>
					{picked.length ? m.portal_pay_now({ amount: money(total) }) : m.portal_pay_pick()}
				</Button>
			{/if}
		{/if}
	</Card.Content>
</Card.Root>

<DocumentsCard person={d.person.id} docs={data.docs} />

<Card.Root>
	<Card.Header><Card.Title><h2>{m.portal_payments()}</h2></Card.Title></Card.Header>
	<Card.Content>
		{#if d.payments.length === 0}
			<p class="text-sm text-muted-foreground">{m.portal_no_payments()}</p>
		{:else}
			<ul class="flex flex-col divide-y">
				{#each d.payments as p (p.id)}
					<li class="flex flex-wrap items-center justify-between gap-2 py-2">
						<span>
							<span class="block tabular-nums">{money(p.amount_cents)}</span>
							<span class="text-sm text-muted-foreground">
								{p.received_on ? date(p.received_on) : ''}
								{#if p.status !== 'succeeded'}· {m.portal_not_paid()}{/if}
							</span>
						</span>
						<span class="flex flex-wrap gap-1">
							{#if p.receipt_id}
								<Button
									variant="outline"
									size="sm"
									href="/api/portal/documents/{p.receipt_id}/pdf"
									download
								>
									<FileDownIcon data-icon="inline-start" />
									{m.portal_receipt({ number: p.receipt_number ?? '' })}
								</Button>
							{/if}
							{#if p.credit_note_id}
								<Button
									variant="ghost"
									size="sm"
									href="/api/portal/documents/{p.credit_note_id}/pdf"
									download
								>
									<FileDownIcon data-icon="inline-start" />
									{m.credit_note_number({ number: p.credit_note_number ?? '' })}
								</Button>
							{/if}
						</span>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>
