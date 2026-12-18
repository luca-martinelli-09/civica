<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import Choice from '#lib/components/app/choice.svelte';
	import RichText from '#lib/components/app/rich-text.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Un'informativa pubblicata dall'ente, con il menù di tutte le versioni. */
	let { data }: PageProps = $props();
	const n = $derived(data.notice);
	const key = (v: { version: string; locale: string }) => `${v.version}/${v.locale}`;
	const versions = $derived(
		n.versions.map((v) => ({
			value: key(v),
			label: `${m.notices_version({ version: v.version })} · ${v.locale} · ${
				v.retired_at
					? `${date(v.published_at)} – ${date(v.retired_at)}`
					: m.public_notice_in_force({ date: date(v.published_at) })
			}`
		}))
	);
	function pick(value: string) {
		const v = n.versions.find((x) => key(x) === value);
		if (!v) return;
		const url = `${resolve('/informative/[slug]', { slug: n.slug })}?versione=${encodeURIComponent(v.version)}&lingua=${encodeURIComponent(v.locale)}`;
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(url);
	}
</script>

<svelte:head>
	<title>{n.title} · {n.entity}</title>
</svelte:head>

<div class="min-h-dvh bg-background">
	<header class="border-b bg-card">
		<div class="mx-auto flex max-w-3xl items-center gap-3 px-4 py-3">
			{#if data.site.theme?.icon}
				<img
					src="/api/site/icon?v={data.site.theme.icon}"
					alt=""
					class="size-8 shrink-0 rounded-lg"
				/>
			{/if}
			<span class="truncate font-[650]">{n.entity}</span>
		</div>
	</header>
	<main class="mx-auto flex max-w-3xl flex-col gap-6 px-4 py-6">
		<header class="flex flex-wrap items-end justify-between gap-3">
			<div class="flex flex-col gap-2">
				<h1 class="type-page">{n.title}</h1>
				<p class="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
					{m.notices_version({ version: n.version })} · {n.locale}
					· {m.notices_published({ date: date(n.published_at) })}
					{#if n.retired_at}
						<Badge variant="outline">{m.notices_retired({ date: date(n.retired_at) })}</Badge>
					{/if}
				</p>
			</div>
			{#if n.versions.length > 1}
				<Field.Field class="w-full sm:w-80">
					<Field.FieldLabel for="notice-version">{m.public_notice_versions()}</Field.FieldLabel>
					<Choice id="notice-version" items={versions} value={key(n)} onchange={pick} />
				</Field.Field>
			{/if}
		</header>

		<RichText html={n.body} class="text-[15px]" />
	</main>
</div>
