<script lang="ts">
	import { resolve } from '$app/paths';
	import RichText from '#lib/components/app/rich-text.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Un'informativa pubblicata dall'ente, con l'elenco di tutte le versioni. */
	let { data }: PageProps = $props();
	const n = $derived(data.notice);
	const href = (v: { version: string; locale: string }) =>
		`${resolve('/informative/[slug]', { slug: n.slug })}?versione=${encodeURIComponent(v.version)}&lingua=${encodeURIComponent(v.locale)}`;
</script>

<svelte:head>
	<title>{n.title} · {n.entity}</title>
</svelte:head>

<div class="min-h-dvh bg-background">
	<header class="border-b bg-card">
		<div class="mx-auto flex max-w-3xl items-center gap-2 px-4 py-3">
			<span class="truncate font-[650]">{n.entity}</span>
		</div>
	</header>
	<main class="mx-auto flex max-w-3xl flex-col gap-6 px-4 py-6">
		<header class="flex flex-col gap-2">
			<h1 class="type-page">{n.title}</h1>
			<p class="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
				{m.notices_version({ version: n.version })} · {n.locale}
				· {m.notices_published({ date: date(n.published_at) })}
				{#if n.retired_at}
					<Badge variant="outline">{m.notices_retired({ date: date(n.retired_at) })}</Badge>
				{/if}
			</p>
		</header>

		<RichText html={n.body} class="text-[15px]" />

		{#if n.versions.length > 1}
			<section class="flex flex-col gap-2 border-t pt-4">
				<h2 class="type-section">{m.public_notice_versions()}</h2>
				<ul class="flex flex-col gap-1 text-sm">
					{#each n.versions as v (`${v.version}/${v.locale}`)}
						{@const shown = v.version === n.version && v.locale === n.locale}
						<li>
							{#if shown}
								<span class="font-medium"
									>{m.notices_version({ version: v.version })} · {v.locale}</span
								>
							{:else}
								<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
								<a class="underline-offset-4 hover:underline" href={href(v)}
									>{m.notices_version({ version: v.version })} · {v.locale}</a
								>
							{/if}
							<span class="text-muted-foreground">
								· {v.retired_at
									? `${date(v.published_at)} – ${date(v.retired_at)}`
									: m.public_notice_in_force({ date: date(v.published_at) })}
							</span>
						</li>
					{/each}
				</ul>
			</section>
		{/if}
	</main>
</div>
