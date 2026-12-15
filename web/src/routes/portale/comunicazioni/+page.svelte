<script lang="ts">
	import MailIcon from '@lucide/svelte/icons/mail';
	import MailOpenIcon from '@lucide/svelte/icons/mail-open';
	import { SvelteSet } from 'svelte/reactivity';
	import { api } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/**
	 * Le comunicazioni dell'ente (avvisi, ricevute, conferme), dalla più recente. Aprire la pagina
	 * le segna come viste, come aprire il campanello; le nuove restano evidenziate finché si è qui.
	 */
	let { data }: PageProps = $props();

	// le comunicazioni aperte per intero ("Leggi tutto"); l'estratto è di 240 caratteri
	const open = new SvelteSet<string>();
	const toggle = (id: string) => {
		if (!open.delete(id)) open.add(id);
	};
	const longer = (n: { excerpt: string; body: string }) => n.body !== '' && n.excerpt.endsWith('…');

	$effect(() => {
		if (!data.center.unread) return;
		// segnarle viste è un di più: se non riesce, restano nuove alla prossima visita
		api('/notifications/seen', { method: 'POST' }).catch(() => {});
	});
</script>

<svelte:head><title>{m.portal_nav_messages()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_messages()} description={m.portal_messages_description()} />

{#if data.center.items.length === 0}
	<EmptyState title={m.notifications_none()} />
{:else}
	<ul class="flex flex-col divide-y overflow-hidden rounded-xl bg-card ring-1 ring-foreground/10">
		{#each data.center.items as n (n.id)}
			<li class="flex gap-4 px-5 py-4 md:px-6">
				<span
					class={[
						'flex size-10 shrink-0 items-center justify-center rounded-full',
						n.unread ? 'bg-primary/10 text-primary' : 'bg-muted text-muted-foreground'
					]}
					aria-hidden="true"
				>
					{#if n.unread}<MailIcon class="size-5" />{:else}<MailOpenIcon class="size-5" />{/if}
				</span>
				<span class="flex min-w-0 flex-1 flex-col gap-1">
					<span class="flex flex-wrap items-center gap-2">
						<span class="font-semibold">{n.subject}</span>
						{#if n.unread}<Chip>{m.notifications_new()}</Chip>{/if}
					</span>
					{#if open.has(n.id)}
						<span id="testo-{n.id}" class="max-w-prose text-sm whitespace-pre-line">{n.body}</span>
					{:else}
						<span id="testo-{n.id}" class="max-w-prose text-sm text-muted-foreground">
							{n.excerpt}
						</span>
					{/if}
					<span class="flex flex-wrap items-center gap-x-3 gap-y-1">
						<span class="text-xs text-muted-foreground">{dateTime(n.queued_at)}</span>
						{#if longer(n)}
							<button
								type="button"
								class="min-h-11 rounded-sm text-sm font-medium text-primary outline-none hover:underline focus-visible:ring-[3px] focus-visible:ring-ring sm:min-h-0"
								aria-expanded={open.has(n.id)}
								aria-controls="testo-{n.id}"
								onclick={() => toggle(n.id)}
							>
								{open.has(n.id) ? m.portal_messages_less() : m.portal_messages_more()}
							</button>
						{/if}
					</span>
				</span>
			</li>
		{/each}
	</ul>
{/if}
