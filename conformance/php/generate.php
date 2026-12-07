<?php

// Runs every case in ../cases through setbased/rijksregisternummer and writes ../fixtures/<group>.json with a
// provenance header. Each fixture entry is self-contained: { id, input, out }.
//
// Every register number comes from the made-up inputs in spec(): nothing is copied from the upstream tests or
// documentation. Cases refer to those numbers by key ({ "$number": "rrn-main" }) or to a derivation by name
// ({ "$gen": "a_human" }), and fixtures/synthetic.json maps every number and derived literal to its inputs.

declare(strict_types=1);

require __DIR__ . '/vendor/autoload.php';

use SetBased\Rijksregisternummer\Rijksregisternummer as R;
use SetBased\Rijksregisternummer\RijksregisternummerHelper as H;

const GENERATOR = 'conformance/php/generate.php';
const DEFAULT_PATTERN = '/[\.\-\ ]/';

$casesDir = dirname(__DIR__) . '/cases';
$outDir = dirname(__DIR__) . '/fixtures';
@mkdir($outDir, 0o755, true);

$installed = json_decode((string) file_get_contents(__DIR__ . '/vendor/composer/installed.json'), true);
$versions = [];
foreach ($installed['packages'] ?? $installed as $package) {
    $versions[$package['name']] = $package['version'];
}
ksort($versions);

$registry = registry();
$created = [];
foreach (glob($casesDir . '/*.json') ?: [] as $file) {
    $group = basename($file, '.json');
    $cases = json_decode((string) file_get_contents($file), true, flags: JSON_THROW_ON_ERROR);
    $out = [];
    foreach ($cases['cases'] as $case) {
        $entries = [];
        // A case with "each" runs once per spec number whose isValid() result is that category.
        if (isset($case['each'])) {
            foreach ($registry['numbers'] as $key => $entry) {
                // A raw number is never made from its birthday by a test: a port does not build a Birthday
                // from a date that has passed or from an unknown year (decision 2). PHP still makes it.
                if ($case['fn'] === 'create' && is_raw($entry['birthday'])) {
                    continue;
                }
                if ($case['each'] === 'all' || $entry['isValid'] === $case['each']) {
                    $reference = $case['fn'] === 'create' ? ['$spec' => $key] : ['$number' => $key];
                    $entries[] = emit($case, str_replace('*', $key, $case['id']), $reference, $registry);
                }
            }
        } else {
            $entries[] = emit($case, $case['id'], $case['input'] ?? null, $registry);
        }
        foreach ($entries as $entry) {
            $out[] = $entry;
            if ($group === 'create') {
                $created[$entry['id']] = $entry;
            }
        }
    }
    write("$outDir/$group.json", provenance($versions) + ['group' => $group, 'cases' => $out]);
}

// A number PHP's create() returns for a case outside spec() derives from that case's made-up input too.
$known = array_column($registry['numbers'], 'value');
foreach ($created as $id => $entry) {
    preg_match_all('/\d{11,}/', (string)json_encode($entry['out']), $matches);
    foreach (array_unique($matches[0]) as $literal) {
        if (!in_array($literal, $known, true)) {
            $known[] = $literal;
            $registry['derived']["case-$id"] = [
                'of' => "the input of case $id",
                'how' => 'PHP create() output for a made-up case input',
                'value' => $literal,
            ];
        }
    }
}

write("$outDir/synthetic.json", provenance($versions) + $registry);

//----------------------------------------------------------------------------------------------------------------------
// Made-up inputs

/**
 * key => [birthday, sequence, type, what PHP's isValid() says about create()'s result].
 *
 * 'valid', 'invalid' or 'throws'. The last three groups hold inputs that PHP's create() turns into a number
 * its own isValid() rejects, can't inspect, or accepts for input it should have refused.
 *
 * No made-up number is anyone's real number. Two rules, and tests/synthetic_only.rs checks both:
 *
 * - Every valid number is for a birth date that has not happened yet: a year from 2090 to 2099, for a
 *   complete date as for an incomplete one. The register cannot have assigned it, whatever the sequence
 *   number. A high sequence is not a safe choice on a past date: sequences up to 997 and 998 are assigned.
 * - Every other number is one the register never assigns: a date that does not exist, a sequence of 000 or
 *   999, or a month outside the four bands. The 1900 base is only reached this way, so its arithmetic is
 *   tested without a past date that could be someone's.
 *
 * PHP's create() is run on these inputs, and the test recomputes what PHP returns from them.
 *
 * @return array<string, array{0: string, 1: int, 2: int, 3: string}>
 */
function spec(): array
{
    $rrn = H::TYPE_RIJKSREGISTERNUMMER;
    $bisUnknown = H::TYPE_BISNUMMER_UNKNOWN_GENDER;
    $bisKnown = H::TYPE_BISNUMMER_KNOWN_GENDER;
    $selfAssigned = H::TYPE_SELF_ASSIGNED;

    return [
        // Complete birth dates that have not happened yet.
        'rrn-main' => ['2093-09-17', 3, $rrn, 'valid'],
        'rrn-woman-november' => ['2091-11-02', 4, $rrn, 'valid'],
        'rrn-woman-october' => ['2099-10-19', 2, $rrn, 'valid'],
        'rrn-born-june' => ['2094-06-30', 2, $rrn, 'valid'],
        'rrn-leap-day-woman' => ['2092-02-29', 4, $rrn, 'valid'],
        'rrn-leap-day-man' => ['2096-02-29', 1, $rrn, 'valid'],
        'rrn-check-digits-01' => ['2090-08-30', 7, $rrn, 'valid'],
        'bis-unknown-gender' => ['2093-09-17', 2, $bisUnknown, 'valid'],
        'bis-known-gender' => ['2091-11-02', 1, $bisKnown, 'valid'],
        'self-assigned' => ['2094-06-30', 2, $selfAssigned, 'valid'],
        // The last encoded month of each band.
        'month-12' => ['2096-12-17', 3, $rrn, 'valid'],
        'month-32' => ['2096-12-17', 2, $bisUnknown, 'valid'],
        'month-52' => ['2096-12-17', 1, $bisKnown, 'valid'],
        'month-72' => ['2096-12-17', 2, $selfAssigned, 'valid'],
        // The month is unknown: the same years.
        'year-known-only' => ['2091-00-00', 4, $rrn, 'valid'],
        'year-known-day-99' => ['2096-00-99', 2, $rrn, 'valid'],
        'month-20' => ['2092-00-00', 2, $bisUnknown, 'valid'],
        'month-40' => ['2093-00-00', 1, $bisKnown, 'valid'],
        'month-60' => ['2094-00-00', 2, $selfAssigned, 'valid'],
        // Invalid numbers, which the register never assigns: a date that does not exist, or a sequence of 0 or 999.
        'invalid-date-feb-30' => ['2004-02-30', 1, $rrn, 'invalid'],
        'invalid-date-feb-29' => ['2001-02-29', 1, $rrn, 'invalid'],
        'invalid-date-april-31' => ['2004-04-31', 1, $rrn, 'invalid'],
        'sequence-zero' => ['2095-09-17', 0, $rrn, 'invalid'],
        'sequence-999' => ['2095-09-17', 999, $rrn, 'invalid'],
        // The same on the 1900 base: raw digits for the getters, which no port builds from this passed date.
        'sequence-999-1900' => ['1983-09-17', 999, $rrn, 'invalid'],
        // An unknown birth year, which only exists in series the register is assigning: shown with a sequence it never assigns.
        'unknown-year-sequence-999' => ['2000-00-99', 999, $rrn, 'invalid'],
        // The same on the 1900 base.
        'unknown-year-1900-sequence-999' => ['1900-00-99', 999, $rrn, 'invalid'],
        // A number isValid() can't inspect: the month is outside the four bands. The year is one nobody has
        // been born in yet, because the month alone is not relied on.
        'invalid-month-13' => ['2093-13-17', 1, $rrn, 'throws'],
        // Inputs PHP's create() should refuse: a birthday that is not a date, and a year outside 1900-2099.
        'birthday-garbage' => ['not-a-date', 999, $rrn, 'invalid'],
        // PHP makes a number for it: for a date that does not exist one isValid() rejects.
        'year-below-1900' => ['1899-02-30', 998, $rrn, 'invalid'],
        // PHP takes the third and fourth character of the year, so this is the number of 2099-10-19 with sequence 2.
        'year-2199' => ['2199-10-19', 2, $rrn, 'valid'],
    ];
}

/**
 * Whether a port must never build this birthday into a number. A number made from a date that has passed,
 * or from an unknown birth year, is unassignable only because of its sequence number. So it is kept as raw
 * digits: a test reads getters on it past its constructors, and never calls create() with it.
 */
function is_raw(string $birthday): bool
{
    // Not a date: no port can build a Birthday from it.
    if (!preg_match('/^\d{4}-\d{2}-\d{2}$/', $birthday)) {
        return false;
    }
    // An unknown birth year: the year digits of the number are 00 and the month is 00.
    if (substr($birthday, 2, 2) === '00' && (int)substr($birthday, 5, 2) === 0) {
        return true;
    }
    $year = (int)substr($birthday, 0, 4);

    // A calendar date that has passed.
    return $year < 2090 && checkdate((int)substr($birthday, 5, 2), (int)substr($birthday, 8, 2), $year);
}

/** @return array{numbers: array<string, array>, derived: array<string, array>} */
function registry(): array
{
    $numbers = [];
    foreach (spec() as $key => [$birthday, $sequence, $type, $expected]) {
        $value = H::create($birthday, $sequence, $type);
        $isValid = attempt(fn() => H::isValid($value));
        $actual = !$isValid['ok'] ? 'throws' : ($isValid['value'] ? 'valid' : 'invalid');
        if ($actual !== $expected) {
            throw new RuntimeException("$key: expected isValid() to be $expected, got $actual");
        }
        $numbers[$key] = [
            'value' => $value,
            'birthday' => $birthday,
            'sequence' => $sequence,
            'type' => $type,
            'isValid' => $actual,
        ];
    }

    return ['numbers' => $numbers, 'derived' => derivations($numbers)];
}

/** @return array<string, array{of: string, how: string, value: string}> */
function derivations(array $numbers): array
{
    $a = $numbers['rrn-main']['value'];
    [$yy, $mm, $dd, $nnn, $cc] = explode('.', str_replace('-', '.', H::format($a)));
    $lastDigit = (int)substr($a, 10, 1);

    return [
        // Human format, and the separators clean() removes by default.
        'a_human' => ['of' => 'rrn-main', 'how' => 'human format yy.mm.dd-nnn.cc', 'value' => "$yy.$mm.$dd-$nnn.$cc"],
        'a_spaces' => ['of' => 'rrn-main', 'how' => 'groups joined by spaces', 'value' => "$yy $mm $dd $nnn $cc"],
        'a_dots_space_dash' => [
            'of' => 'rrn-main',
            'how' => 'groups joined by dots, a space and a dash',
            'value' => "$yy.$mm.$dd - $nnn.$cc",
        ],
        'a_leading_space' => ['of' => 'rrn-main', 'how' => 'leading space', 'value' => " $a"],
        'a_trailing_space' => ['of' => 'rrn-main', 'how' => 'trailing space', 'value' => "$a "],
        // Characters the default pattern keeps.
        'a_slash' => ['of' => 'rrn-main', 'how' => 'slash after the fourth digit', 'value' => substr($a, 0, 4) . '/' . substr($a, 4)],
        'a_tab' => ['of' => 'rrn-main', 'how' => 'trailing tab', 'value' => "$a\t"],
        'a_letters' => ['of' => 'rrn-main', 'how' => 'prefix abc', 'value' => "abc$a"],
        'a_arabic_indic' => [
            'of' => 'rrn-main',
            'how' => 'each digit replaced by an Arabic-Indic digit',
            'value' => strtr($a, array_combine(['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'], ['٠', '١', '٢', '٣', '٤', '٥', '٦', '٧', '٨', '٩'])),
        ],
        // Removed only by the /\D/ pattern.
        'a_mixed_nondigits' => [
            'of' => 'rrn-main',
            'how' => 'a newline, a backspace and a non-ASCII letter inserted',
            'value' => substr($a, 0, 3) . "\n" . substr($a, 3, 4) . "\x08" . substr($a, 7, 2) . 'é' . substr($a, 9),
        ],
        // Wrong lengths.
        'a_ten_digits' => ['of' => 'rrn-main', 'how' => 'last digit dropped', 'value' => substr($a, 0, 10)],
        'a_twelve_digits' => ['of' => 'rrn-main', 'how' => 'a 7 appended', 'value' => "{$a}7"],
        // Newlines around a valid number.
        'a_trailing_newline' => ['of' => 'rrn-main', 'how' => 'trailing LF', 'value' => "$a\n"],
        'a_trailing_crlf' => ['of' => 'rrn-main', 'how' => 'trailing CRLF', 'value' => "$a\r\n"],
        'a_leading_newline' => ['of' => 'rrn-main', 'how' => 'leading LF', 'value' => "\n$a"],
        // A wrong check digit: the last digit plus one, modulo ten.
        'a_wrong_check' => [
            'of' => 'rrn-main',
            'how' => 'last check digit plus one, modulo ten',
            'value' => substr($a, 0, 10) . (string)(($lastDigit + 1) % 10),
        ],
    ];
}

/** Replaces { "$number": key }, { "$spec": key } and { "$gen": name } by their literal, recursively. */
function resolve(mixed $value, array $registry): mixed
{
    if (!is_array($value)) {
        return $value;
    }
    if (array_key_exists('$number', $value)) {
        return $registry['numbers'][$value['$number']]['value'];
    }
    if (array_key_exists('$spec', $value)) {
        $entry = $registry['numbers'][$value['$spec']];

        return ['birthday' => $entry['birthday'], 'sequence' => $entry['sequence'], 'type' => $entry['type']];
    }
    if (array_key_exists('$gen', $value)) {
        return $registry['derived'][$value['$gen']]['value'];
    }

    return array_map(fn(mixed $item) => resolve($item, $registry), $value);
}

//----------------------------------------------------------------------------------------------------------------------
// Cases

function run(string $fn, string $id, mixed $input): mixed
{
    return match ($fn) {
        'clean' => clean($input),
        'format' => result(fn() => H::format($input)),
        'isValid' => result(fn() => H::isValid($input)),
        'inspect' => inspect($input),
        'create' => create($input),
        'construct' => construct($input),
        default => throw new InvalidArgumentException("unknown fn $fn in case $id"),
    };
}

/** Resolves a case's input and runs it: one self-contained fixture entry. */
function emit(array $case, string $id, mixed $input, array $registry): array
{
    $input = resolve($input, $registry);

    return ['id' => $id, 'input' => $input, 'out' => run($case['fn'], $id, $input)];
}

function clean(array $input): array
{
    $mode = $input['mode'];
    $pattern = match ($mode) {
        'separators' => DEFAULT_PATTERN,
        'non_digits' => '/\D/',
        default => (string)preg_replace('/^pattern:/', '', $mode),
    };

    return result(fn() => H::clean($input['value'], $pattern));
}

/** Every getter on one number, clean or dirty. */
function inspect(array|string $input): array
{
    $machine = H::clean(is_array($input) ? $input['value'] : $input);

    return [
        'machineFormat' => $machine,
        'isValid' => result(fn() => H::isValid($machine)),
        'birthday' => result(fn() => H::getBirthday($machine)),
        'birthYear' => result(fn() => H::getBirthYear($machine)),
        'birthMonth' => result(fn() => H::getBirthMonth($machine)),
        'birthDayOfMonth' => result(fn() => H::getBirthDayOfMonth($machine)),
        'checkDigits' => result(fn() => H::getCheckDigits($machine)),
        'gender' => result(fn() => H::getGender($machine)),
        'sequenceNumber' => result(fn() => H::getSequenceNumber($machine)),
        'type' => result(fn() => H::getType($machine)),
        'isBis' => result(fn() => H::isBis($machine)),
        'isKnownBirthday' => result(fn() => H::isKnownBirthday($machine)),
        'isRijksregisternummer' => result(fn() => H::isRijksregisternummer($machine)),
        'isSelfAssigned' => result(fn() => H::isSelfAssigned($machine)),
        'humanFormat' => result(fn() => H::format($machine)),
    ];
}

/** Both create() methods and computeCheckDigits() on one input. */
function create(array $input): array
{
    $birthday = $input['birthday'];
    $sequence = $input['sequence'];
    $type = $input['type'] ?? H::TYPE_RIJKSREGISTERNUMMER;

    $helper = result(fn() => H::create($birthday, $sequence, $type));
    if (array_key_exists('value', $helper)) {
        $helper['isValid'] = result(fn() => H::isValid($helper['value']));
    }

    return [
        'helper' => $helper,
        'object' => result(fn() => (string)R::create($birthday, $sequence, $type)),
        'checkDigits' => result(fn() => H::computeCheckDigits($birthday, $sequence, $type)),
    ];
}

/** The object constructor on one value, clean or dirty, with the default or a given pattern. */
function construct(array|string|null $input): array
{
    $value = is_array($input) ? $input['value'] : $input;
    $pattern = is_array($input) ? ($input['pattern'] ?? DEFAULT_PATTERN) : DEFAULT_PATTERN;

    return result(function () use ($value, $pattern) {
        $object = new R($value, $pattern);

        return ['machineFormat' => $object->machineFormat(), 'humanFormat' => $object->humanFormat(), 'toString' => (string)$object];
    });
}

//----------------------------------------------------------------------------------------------------------------------
// Output

/**
 * Runs $fn. A success is { ok: true, value, warnings: [...] }; a throw is { ok: false, error, message, warnings }.
 * PHP warnings are collected, never printed.
 */
function attempt(callable $fn): array
{
    $warnings = [];
    set_error_handler(static function (int $severity, string $message) use (&$warnings): bool {
        $warnings[] = [
            'severity' => match ($severity) {
                E_WARNING, E_CORE_WARNING, E_COMPILE_WARNING, E_USER_WARNING => 'warning',
                E_NOTICE, E_USER_NOTICE => 'notice',
                E_DEPRECATED, E_USER_DEPRECATED => 'deprecated',
                default => (string)$severity,
            },
            'message' => without_digits($message),
        ];

        return true;
    });

    try {
        return ['ok' => true, 'value' => $fn(), 'warnings' => $warnings];
    } catch (Throwable $e) {
        return ['ok' => false, 'error' => get_class($e), 'message' => $e->getMessage(), 'warnings' => $warnings];
    } finally {
        restore_error_handler();
    }
}

/** The same as a fixture value: { value } or { error, message }, plus { warnings } when PHP warned. */
function result(callable $fn): array
{
    $attempt = attempt($fn);
    if (!$attempt['ok']) {
        // PHP's messages quote the input. No digit of it is kept, so a fixture never repeats a number.
        return warnings_of($attempt) + ['error' => $attempt['error'], 'message' => without_digits($attempt['message'])];
    }

    return warnings_of($attempt) + ['value' => $attempt['value']];
}

/** `text` with every run of digits, of any script, replaced by a number sign. Nothing is kept of text that is not UTF-8. */
function without_digits(string $text): string
{
    if (!preg_match('//u', $text)) {
        return '';
    }

    return preg_replace('/\p{Nd}+/u', '#', $text);
}

/** The `warnings` key when PHP warned, and nothing otherwise. */
function warnings_of(array $attempt): array
{
    return $attempt['warnings'] === [] ? [] : ['warnings' => $attempt['warnings']];
}

/** @param array<string, string> $versions */
function provenance(array $versions): array
{
    return ['generated_by' => ['generator' => GENERATOR, 'php' => PHP_VERSION, 'packages' => $versions]];
}

function write(string $path, array $data): void
{
    file_put_contents($path, json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n");
}
