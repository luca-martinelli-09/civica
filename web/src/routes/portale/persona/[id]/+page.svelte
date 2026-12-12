<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import WalletIcon from '@lucide/svelte/icons/wallet';
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PhotoField from '#lib/components/app/photo-field.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { enrollmentStatus } from '../../../(app)/offerte/status.js';
	import type { PageProps } from './$types';
	import DocumentsCard from './documents-card.svelte';
	import RegisterCard from './register-card.svelte';
	import { choose } from '../../famiglia.svelte.js';
	import { dues } from '../../rate.js';

	let { data }: PageProps = $props();
	const d = $derived(data.detail);
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

	const due = $derived(dues([d]));
	const total = $derived(due.reduce((s, i) => s + i.left, 0));
</script>

<svelte:head><title>{d.person.first_name} {d.person.last_name}</title></svelte:head>

<PageHeader
	title="{d.person.first_name} {d.person.last_name}"
	crumbs={[{ label: m.portal_nav_profile(), href: resolve('/portale/profilo') }]}
/>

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
			<ul class="flex flex-col gap-1">
				{#each d.enrollments as e (e.id)}
					<li>
						<a
							href={resolve('/portale/iscrizioni/[id]', { id: e.id })}
							class="-mx-2 flex min-h-11 items-start justify-between gap-2 rounded-md px-2 py-1 outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring"
						>
							<span>
								<span class="block font-medium">{e.offer_name}</span>
								{#if e.choices.length}
									<span class="text-sm text-muted-foreground">{e.choices.join(' · ')}</span>
								{/if}
							</span>
							<span class="flex items-center gap-1">
								<Badge variant="outline">{enrollmentStatus[e.status]?.() ?? e.status}</Badge>
								<ChevronRightIcon class="size-4 text-muted-foreground" aria-hidden="true" />
							</span>
						</a>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>

<RegisterCard person={d.person.id} lessons={data.lessons} recoveries={data.recoveries} />

<a
	href={resolve('/portale/pagamenti')}
	onclick={() => choose(d.person.id)}
	class="flex min-h-16 items-center gap-3 rounded-xl bg-card px-5 py-4 ring-1 ring-foreground/10 outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring"
>
	<WalletIcon class="size-6 text-muted-foreground" aria-hidden="true" />
	<span class="flex flex-1 flex-col">
		<span class="font-medium">{m.portal_payments()}</span>
		<span class="text-sm text-muted-foreground">
			{due.length ? m.portal_left_to_pay({ amount: money(total) }) : m.portal_nothing_due()}
		</span>
	</span>
	<ChevronRightIcon class="text-muted-foreground" aria-hidden="true" />
</a>

<DocumentsCard person={d.person.id} docs={data.docs} />
