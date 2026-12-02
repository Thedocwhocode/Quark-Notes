// The icons the app carries, chosen by hand: a short list of names that
// make sense on a folder, instead of every icon of the four sets. A name is
// kept from each set that has an icon by exactly that name (the sets share
// many names, and each draws them its own way); Healthicons, made for
// health work, adds its own list on top.
//
// To offer one more icon, add its name here; scripts/folder-icons.mjs
// takes it from every set that has it. A name no set has fails the tests
// (folderIcons.test.ts), so a typo never goes unnoticed.

/** Names taken from every set that has them. */
export const COMMON = [
  // Folders, files and keeping things
  "folder", "folders", "file", "files", "archive", "inbox", "box", "package", "stack", "notebook", "note", "notes", "clipboard", "clipboard-list", "list", "checklist", "bookmark", "bookmarks", "tag", "tags", "flag", "pin", "paperclip", "trash",
  // Marks
  "star", "heart", "sparkles", "bolt", "fire", "flame", "target", "trophy", "medal", "award", "crown", "diamond", "gift", "rocket", "puzzle", "bulb", "lightbulb", "infinity", "eye", "lock", "key", "shield", "bell", "alarm", "clock", "hourglass",
  // People
  "user", "users", "baby", "accessible", "wheelchair", "hand", "fingerprint",
  // Health
  "heartbeat", "activity", "stethoscope", "pill", "pills", "vaccine", "syringe", "thermometer", "bandage", "first-aid-kit", "ambulance", "hospital", "dna", "virus", "bacteria", "brain", "tooth", "bone", "skull", "lungs", "microscope", "flask", "test-tube", "test-tubes", "atom", "radioactive", "biohazard", "emergency-bed", "nurse", "dental",
  // Study and writing
  "book", "books", "book-open", "library", "school", "certificate", "graduation-cap", "pencil", "pen", "feather", "highlighter", "ruler", "math", "calculator", "abacus", "language", "quote", "presentation", "chalkboard", "backpack",
  // Work and money
  "briefcase", "building", "buildings", "calendar", "chart-bar", "chart-line", "chart-pie", "report", "receipt", "wallet", "coins", "coin", "cash", "credit-card", "bank", "piggy-bank", "scale", "gavel", "mail", "envelope", "message", "messages", "phone", "headset", "megaphone",
  // Tech
  "code", "terminal", "bug", "database", "server", "cloud", "cpu", "laptop", "device-desktop", "device-mobile", "keyboard", "robot", "wifi", "settings", "tool", "tools", "wrench", "hammer", "plug", "battery",
  // Art and media
  "palette", "brush", "camera", "photo", "image", "movie", "film", "video", "music", "headphones", "microphone", "guitar-pick", "piano", "masks-theater", "paint-brush",
  // Home and travel
  "home", "house", "sofa", "bed", "lamp", "door", "car", "bus", "train", "plane", "bike", "bicycle", "ship", "boat", "anchor", "map", "globe", "world", "compass", "luggage", "suitcase", "tent", "mountain", "beach",
  // Nature, food and sport
  "leaf", "tree", "trees", "plant", "flower", "seedling", "sun", "moon", "cloud-rain", "snowflake", "umbrella", "paw", "cat", "dog", "fish", "bird", "coffee", "cup", "pizza", "apple", "carrot", "bread", "cake", "wine", "beer", "cookie", "chef-hat", "ball-football", "ball-basketball", "soccer-ball", "basketball", "tennis-ball", "barbell", "run", "swim", "yoga",
];

/** Names taken from Healthicons alone, chosen for clinical and study folders. */
export const HEALTH = [
  "accident-and-emergency", "ambulatory-clinic", "admissions", "allergies", "antibody", "asthma", "asthma-inhaler",
  "bacteria", "biochemistry-laboratory", "biopsy", "blood-bag", "blood-cells", "blood-drop", "blood-pressure", "blood-pressure-monitor", "blood-transfusion", "blood-vessel", "body", "bone", "book", "burn-unit",
  "cardiogram", "cardiology", "cast", "coronary-care-unit", "cpr", "critical-care", "crutches",
  "defibrillator", "dental-hygiene", "dermatology", "diabetes", "diagnostics", "dialysis", "dna", "doctor", "doctor-female", "doctor-male",
  "ear-nose-throat", "ecmo", "elderly", "emergency-post", "endocrinology", "endotracheal-tube", "exercise", "eye",
  "fetus", "gastroenterology", "general-surgery", "geriatrics", "gynecology",
  "head", "health", "health-worker", "heart", "heart-organ", "heartbeat", "hematology", "hepatology", "hospital", "hospitalized",
  "i-certificate-paper", "i-exam-multiple-choice", "i-training-class", "icd-10", "infusion-pump", "intensive-care-unit", "intestine", "intravenous-bag", "intravenous-drip",
  "kidneys", "laryngoscope", "liver", "lungs", "malaria-microscope", "mammogram", "medical-advice", "medical-records", "medical-sample", "medicine-bottle", "medicines", "mental-health", "microscope",
  "nephrology", "nerve", "neuro-surgery", "neurology", "nurse", "nutrition",
  "observation", "odontology", "oncology", "opthalmology", "orthopaedics", "outpatient", "oxygen-tank",
  "palliative-care", "pancreas", "patient-band", "pediatric-surgery", "pediatrics", "pharmacy", "physical-therapy", "pill-1", "pneumonia", "pregnant", "prescription-document", "psychology", "pulse-oximeter",
  "radiology", "respirology", "rheumatology", "rx",
  "skeleton", "skull", "sonography", "spine", "stethoscope", "stomach", "syringe", "syringe-vaccine",
  "telemedicine", "test-tubes", "thermometer-digital", "thyroid", "tooth", "ultrasound-scanner", "urology",
  "vascular-surgery", "ventilator", "virus", "wheelchair", "xray",
];
