<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import MailIcon from '@lucide/svelte/icons/mail';
	import MailOpenIcon from '@lucide/svelte/icons/mail-open';
	import { SvelteSet } from 'svelte/reactivity';
	import { api } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import RichText from '#lib/components/app/rich-text.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/**
	 * Le comunicazioni dell'ente (avvisi, ricevute, conferme), dalla più recente. Aprire la pagina
	 * le segna come viste, come aprire il campanello; le nuove restano evidenziate finché si è qui.
	 */
	let { data }: PageProps = $props();

	// il testo con i suoi a capo (come nell'email), chiuso a quattro righe; «Leggi tutto» lo apre,
	// e compare solo se il testo è davvero più lungo di così
	const open = new SvelteSet<string>();
	const cut = new SvelteSet<string>();
	const toggle = (id: string) => {
		if (!open.delete(id)) open.add(id);
	};
	/** Il testo chiuso: gli a capo restano, le righe vuote no (le quattro righe vanno al contenuto). */
	const preview = (n: { body: string; excerpt: string }) =>
		n.body ? n.body.trim().replace(/\n\s*\n+/g, '\n') : n.excerpt;
	/**
	 * Il testo a pezzi, con i link cliccabili. Il link dell'email (che valeva solo lì) arriva come
	 * pagina dell'area riservata: si apre qui, con un'etichetta al posto dell'indirizzo.
	 */
	function pieces(text: string) {
		return text.split(/(https?:\/\/[^\s]+[^\s.,;:!?)»])/).map((part, i) => {
			if (i % 2 === 0) return { text: part };
			const url = new URL(part);
			return url.pathname.startsWith('/portale/')
				? { text: m.portal_messages_open(), href: `${url.pathname}${url.search}`, inside: true }
				: { text: part, href: part, inside: false };
		});
	}
	/** Segna se il testo chiuso è tagliato, anche quando cambia la larghezza. */
	function clamped(el: HTMLElement, id: string) {
		const check = () => {
			if (open.has(id)) return;
			if (el.scrollHeight > el.clientHeight + 1) cut.add(id);
			else cut.delete(id);
		};
		const observer = new ResizeObserver(check);
		observer.observe(el);
		return { destroy: () => observer.disconnect() };
	}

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
				<div class="flex min-w-0 flex-1 flex-col gap-1">
					<span class="flex flex-wrap items-center gap-2">
						<span class="font-semibold">{n.subject}</span>
						{#if n.unread}<Chip>{m.notifications_new()}</Chip>{/if}
					</span>
					<!-- il testo intero se c'è (con gli a capo), altrimenti l'estratto -->
					<!-- eslint-disable svelte/no-navigation-without-resolve -- pagine dell'area riservata dal testo dell'email, o link esterni -->
					{#if n.html}
						<!-- un avviso col suo formato: chiuso si sfuma, una tabella non si taglia per righe -->
						<div
							id="testo-{n.id}"
							use:clamped={n.id}
							class={[
								'max-w-4xl',
								!open.has(n.id) && 'max-h-24 overflow-hidden text-muted-foreground',
								!open.has(n.id) && cut.has(n.id) && 'mask-b-from-50%'
							]}
						>
							<RichText html={n.html} />
						</div>
					{:else}
						<span
							id="testo-{n.id}"
							use:clamped={n.id}
							class={[
								'max-w-4xl text-sm whitespace-pre-line',
								open.has(n.id) ? 'text-foreground' : 'line-clamp-4 text-muted-foreground'
							]}
							>{#each pieces(open.has(n.id) ? (n.body || n.excerpt).trim() : preview(n)) as p, i (i)}{#if p.href}<a
										href={p.href}
										class="font-medium text-primary underline-offset-4 hover:underline"
										target={p.inside ? undefined : '_blank'}
										rel={p.inside ? undefined : 'noopener noreferrer'}>{p.text}</a
									>{:else}{p.text}{/if}{/each}</span
						>
					{/if}
					<!-- eslint-enable svelte/no-navigation-without-resolve -->
					{#if n.attachment}
						<span>
							<Button variant="outline" size="sm" href={n.attachment.url} download>
								<FileDownIcon data-icon="inline-start" />
								{n.attachment.name}
							</Button>
						</span>
					{/if}
					<span class="flex flex-wrap items-center gap-x-3 gap-y-1">
						<span class="text-xs text-muted-foreground">{dateTime(n.queued_at)}</span>
						{#if cut.has(n.id) || open.has(n.id)}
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
				</div>
			</li>
		{/each}
	</ul>
{/if}
