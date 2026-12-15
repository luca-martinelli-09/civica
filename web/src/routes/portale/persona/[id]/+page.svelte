<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import UserPenIcon from '@lucide/svelte/icons/user-pen';
	import WalletIcon from '@lucide/svelte/icons/wallet';
	import { resolve } from '$app/paths';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PhotoField from '#lib/components/app/photo-field.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { enrollmentStatus } from '../../../(app)/offerte/status.js';
	import type { PageProps } from './$types';
	import RegisterCard from './register-card.svelte';
	import PersonDocuments from '../../person-documents.svelte';
	import { choose } from '../../famiglia.svelte.js';
	import { dues } from '../../rate.js';

	/**
	 * La scheda di una persona della famiglia, come nel back-office: a sinistra quello che fa
	 * (iscrizioni, registro, documenti), a destra foto, tessera e pagamenti.
	 */
	let { data }: PageProps = $props();
	const d = $derived(data.detail);
	const person = $derived(data.family.find((p) => p.id === d.person.id));
	const signer = $derived(data.family.find((p) => p.relation === 'self')?.id);
	const name = $derived(`${d.person.first_name} ${d.person.last_name}`);

	const due = $derived(dues([d]));
	const total = $derived(due.reduce((s, i) => s + i.left, 0));
	const row =
		'-mx-2 flex min-h-11 items-center gap-3 rounded-md px-2 py-1 outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring';
</script>

<svelte:head><title>{name} · {data.site.name}</title></svelte:head>

<PageHeader
	title={name}
	crumbs={[{ label: m.portal_nav_family(), href: resolve('/portale/famiglia') }]}
>
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<Button variant="outline" href="{resolve('/portale/dati')}?persona={d.person.id}">
		<UserPenIcon data-icon="inline-start" />
		{m.portal_person_data()}
	</Button>
</PageHeader>

<div class="grid items-start gap-6 lg:grid-cols-[minmax(0,1fr)_20rem]">
	<div class="flex min-w-0 flex-col gap-6">
		<PageSection title={m.portal_enrollments()}>
			{#if d.enrollments.length === 0}
				<EmptyState compact title={m.portal_no_enrollments()} />
			{:else}
				<ul class="-my-1 flex flex-col divide-y">
					{#each d.enrollments as e (e.id)}
						<li class="py-1">
							<a href={resolve('/portale/iscrizioni/[id]', { id: e.id })} class={row}>
								<span class="flex min-w-0 flex-1 flex-col">
									<span class="truncate font-medium">{e.offer_name}</span>
									{#if e.choices.length}
										<span class="text-sm text-muted-foreground">{e.choices.join(' · ')}</span>
									{/if}
								</span>
								<Chip tone="muted">{enrollmentStatus[e.status]?.() ?? e.status}</Chip>
								<ChevronRightIcon class="size-4 text-muted-foreground" aria-hidden="true" />
							</a>
						</li>
					{/each}
				</ul>
			{/if}
		</PageSection>

		<RegisterCard person={d.person.id} lessons={data.lessons} recoveries={data.recoveries} />

		{#if person}
			<PersonDocuments {person} docs={data.docs} issued={data.issued} {signer}>
				{#snippet heading()}<h2 class="type-section">{m.portal_documents()}</h2>{/snippet}
			</PersonDocuments>
		{/if}
	</div>

	<aside class="flex flex-col gap-6">
		<PageSection title={m.portal_person_photo()}>
			<PhotoField subject={d.person} path="/portal/people/{d.person.id}/photo" />
		</PageSection>

		{#each data.cards as card (card.code)}
			<PageSection title={card.entity_name}>
				{#snippet description()}
					{m.card_number({ number: card.member_number })}{card.type_name
						? ` · ${card.type_name}`
						: ''}
				{/snippet}
				<div class="flex flex-col items-center gap-3">
					<!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG del QR generato dal server, senza testo dell'utente -->
					<div class="size-44 rounded-lg bg-white p-2">{@html card.qr_svg}</div>
					<Chip tone={card.valid ? 'success' : 'danger'}>
						{card.valid ? m.card_valid() : m.card_not_valid()}
					</Chip>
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
				</div>
			</PageSection>
		{/each}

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
	</aside>
</div>
